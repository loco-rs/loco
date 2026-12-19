//! Unit MG (D229): conditional DDL, unique and exclusion constraints, comments, foreign key
//! validation, bulk `change_table`, the internal metadata table and table-name affixes.
//! SQL snapshots are the text `Migrator::plan` gives per dialect (no database needed);
//! behaviour runs on SQLite always and PostgreSQL when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §125 is `guide_*` below.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use common::{dbs, sqlite, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, InternalMetadata, Migrations, Migrator, TableNames};
use loco_orm::{raw, Db, Dialect, Error};

/// The statements one migration runs going up, on `dialect`.
async fn plan(f: fn(&mut Schema), dialect: Dialect) -> Vec<String> {
    let db = sqlite().await;
    Migrator::new(&db, Migrations::new().add(1, "m", F(f)))
        .plan(Direction::Up, dialect)
        .unwrap()
        .into_iter()
        .filter(|l| !l.starts_with("-- "))
        .collect()
}

/// The statements one migration runs going down.
async fn plan_down(f: fn(&mut Schema), dialect: Dialect) -> Vec<String> {
    let db = sqlite().await;
    Migrator::new(&db, Migrations::new().add(1, "m", F(f)))
        .plan(Direction::Down, dialect)
        .unwrap()
        .into_iter()
        .filter(|l| !l.starts_with("-- "))
        .collect()
}

async fn tables(db: &Db) -> Vec<String> {
    use loco_orm::reflect::Reflect;
    let mut all = db.schema().tables().await.unwrap();
    all.retain(|t| !t.contains("schema_migrations") && !t.contains("ar_internal_metadata"));
    all.sort();
    all
}

// -- 1. conditional DDL ---------------------------------------------------------------

#[tokio::test]
async fn conditional_ddl_sql() {
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let up = plan(
            |s| {
                s.create_table_if_not_exists("tags", |t| {
                    t.id();
                    t.string("name").null();
                    t.index("name");
                });
                s.drop_table_if_exists("old_tags");
            },
            dialect,
        )
        .await;
        assert_eq!(
            up[0].matches("CREATE TABLE IF NOT EXISTS").count(),
            1,
            "{up:?}"
        );
        assert!(up[1].starts_with("CREATE INDEX IF NOT EXISTS"), "{up:?}");
        assert_eq!(up[2], r#"DROP TABLE IF EXISTS "old_tags""#);
    }
    // `ADD COLUMN IF NOT EXISTS` is PostgreSQL's; SQLite is decided from the catalog.
    let pg = plan(
        |s| {
            s.add_column_if_not_exists("tags", "slug", |c| {
                c.string().null();
            });
            s.remove_column_if_exists("tags", "old");
        },
        Dialect::Postgres,
    )
    .await;
    assert!(pg[0].contains("ADD COLUMN IF NOT EXISTS"), "{pg:?}");
    assert!(pg[1].contains("DROP COLUMN IF EXISTS"), "{pg:?}");
}

#[tokio::test]
async fn guide_conditional_ddl() {
    for db in dbs("mg_conditional").await {
        let migrator = Migrator::new(
            &db,
            Migrations::new()
                .add(
                    1,
                    "base",
                    F(|s| {
                        s.create_table("tags", |t| {
                            t.id();
                            t.string("name").null();
                        });
                    }),
                )
                .add(
                    2,
                    "again",
                    F(|s| {
                        // Each does nothing: the table, the column and the check are there.
                        s.create_table_if_not_exists("tags", |t| {
                            t.id();
                            t.string("name").null();
                        });
                        s.add_column_if_not_exists("tags", "name", |c| {
                            c.string().null();
                        });
                    }),
                ),
        );
        migrator.up().await.unwrap();
        assert_eq!(tables(&db).await, ["tags"]);
        // Going down does only what going up did: the table the first migration made stays
        // until it is reverted itself, and reverting the second changes nothing.
        migrator.down(1).await.unwrap();
        assert_eq!(tables(&db).await, ["tags"]);
        migrator.down(1).await.unwrap();
        assert!(tables(&db).await.is_empty());

        // `force: true` drops the table first, then creates it.
        let forced = Migrator::new(
            &db,
            Migrations::new().add(
                3,
                "force",
                F(|s| {
                    s.create_table_force("things", |t| {
                        t.id();
                    });
                    s.create_table_force("things", |t| {
                        t.id();
                        t.string("kind").null();
                    });
                }),
            ),
        );
        forced.up().await.unwrap();
        raw::execute("INSERT INTO things (kind) VALUES ('x')")
            .run()
            .on(&db)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn remove_missing_column_without_if_exists_is_an_error_but_with_it_is_not() {
    for db in dbs("mg_missing_column").await {
        Migrator::new(
            &db,
            Migrations::new().add(
                1,
                "base",
                F(|s| {
                    s.create_table("t", |t| {
                        t.id();
                    });
                }),
            ),
        )
        .up()
        .await
        .unwrap();
        let r = Migrator::new(
            &db,
            Migrations::new().add(2, "bad", F(|s| s.remove_column("t", "nope"))),
        )
        .up()
        .await;
        // PostgreSQL raises; SQLite rebuilds the table and drops nothing, as Rails does
        // (migration_test L283 `assert_nothing_raised` on SQLite3Adapter, D1829).
        assert_eq!(
            r.is_err(),
            db.dialect() == Dialect::Postgres,
            "{:?}",
            db.dialect()
        );
        Migrator::new(
            &db,
            Migrations::new().add(3, "fine", F(|s| s.remove_column_if_exists("t", "nope"))),
        )
        .up_to(3)
        .await
        .ok();
    }
}

// -- 2. unique and exclusion constraints ----------------------------------------------

#[tokio::test]
async fn constraint_sql() {
    let pg = plan(
        |s| {
            s.add_unique_constraint("sections", ["position"])
                .deferrable_immediate();
            s.add_unique_constraint_using_index("sections", "unique_index")
                .name("promoted");
            s.add_exclusion_constraint("invoices", "daterange(a, b) WITH &&")
                .using("gist")
                .where_("a IS NOT NULL")
                .deferrable();
        },
        Dialect::Postgres,
    )
    .await;
    assert_eq!(
        pg[0],
        r#"ALTER TABLE "sections" ADD CONSTRAINT "uniq_rails_1e07660b77" UNIQUE ("position") DEFERRABLE INITIALLY IMMEDIATE"#
    );
    assert_eq!(
        pg[1],
        r#"ALTER TABLE "sections" ADD CONSTRAINT "promoted" UNIQUE USING INDEX "unique_index""#
    );
    assert!(
        pg[2].contains("EXCLUDE USING gist (daterange(a, b) WITH &&) WHERE (a IS NOT NULL) DEFERRABLE INITIALLY DEFERRED"),
        "{pg:?}"
    );
    // Going down drops the constraints it added (the one promoted from an index has no inverse).
    let m = Migrations::new().add(
        1,
        "m",
        F(|s| {
            s.add_unique_constraint_using_index("sections", "unique_index");
        }),
    );
    assert!(matches!(
        m.check_reversible(),
        Err(Error::Irreversible { .. })
    ));
}

#[tokio::test]
async fn unique_constraints_are_postgres_only() {
    let db = sqlite().await;
    let r = Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            F(|s| {
                s.create_table("sections", |t| {
                    t.id();
                    t.integer("position");
                });
                s.add_unique_constraint("sections", ["position"]);
            }),
        ),
    )
    .up()
    .await;
    assert!(matches!(r, Err(Error::Unsupported { .. })), "{r:?}");
}

#[tokio::test]
async fn guide_constraints() {
    use loco_orm::reflect::Reflect;
    let Some(db) = common::pg("mg_constraints").await else {
        return;
    };
    let migrator = Migrator::new(
        &db,
        Migrations::new()
            .add(
                1,
                "base",
                F(|s| {
                    s.create_table("sections", |t| {
                        t.id();
                        t.integer("position");
                    });
                    s.create_table("invoices", |t| {
                        t.id();
                        t.date("start_date").null();
                        t.date("end_date").null();
                    });
                }),
            )
            .add(
                2,
                "constrain",
                F(|s| {
                    s.add_unique_constraint("sections", ["position"])
                        .deferrable_immediate()
                        .name("unique_position");
                    s.add_exclusion_constraint(
                        "invoices",
                        "daterange(start_date, end_date) WITH &&",
                    )
                    .using("gist")
                    .name("invoices_date_overlap");
                }),
            ),
    );
    migrator.up().await.unwrap();
    let uniques = db.schema().unique_constraints("sections").await.unwrap();
    assert_eq!(uniques.len(), 1);
    assert_eq!(uniques[0].name, "unique_position");
    assert!(uniques[0].deferrable && !uniques[0].initially_deferred);
    let exclusions = db.schema().exclusion_constraints("invoices").await.unwrap();
    assert_eq!(exclusions.len(), 1);
    assert_eq!(exclusions[0].using, "gist");
    // A second row on the same range is refused.
    raw::execute("INSERT INTO invoices (start_date, end_date) VALUES ('2020-01-01', '2021-01-01')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let r = raw::execute(
        "INSERT INTO invoices (start_date, end_date) VALUES ('2020-12-31', '2021-01-01')",
    )
    .run()
    .on(&db)
    .await;
    assert!(matches!(r, Err(Error::ExclusionViolation(_))), "{r:?}");
    // Reverting removes both.
    migrator.down(1).await.unwrap();
    assert!(db
        .schema()
        .unique_constraints("sections")
        .await
        .unwrap()
        .is_empty());
    assert!(db
        .schema()
        .exclusion_constraints("invoices")
        .await
        .unwrap()
        .is_empty());
    // A name no table has is a configuration error, before any statement.
    let r = Migrator::new(
        &db,
        Migrations::new()
            .add(
                1,
                "base",
                F(|s| {
                    s.create_table("sections", |t| {
                        t.id();
                    });
                }),
            )
            .add(
                9,
                "remove",
                F(|s| s.remove_unique_constraint_named("sections", "nonexistent")),
            ),
    )
    .up_to(9)
    .await;
    assert!(matches!(r, Err(Error::Configuration(_))), "{r:?}");
}

// -- 3. comments ----------------------------------------------------------------------

#[tokio::test]
async fn guide_comments() {
    use loco_orm::reflect::Reflect;
    // SQLite has no comments: changing one raises, as Rails' NotImplementedError does (D2206).
    let db = sqlite().await;
    let err = Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            F(|s| s.change_table_comment("posts", None, Some("Posts"))),
        ),
    )
    .plan(Direction::Up, Dialect::Sqlite)
    .unwrap_err();
    assert!(err.to_string().contains("change_table_comment"), "{err}");
    let pg = plan(
        |s| {
            s.change_column_comment("posts", "title", Some("old"), None);
        },
        Dialect::Postgres,
    )
    .await;
    assert_eq!(pg, [r#"COMMENT ON COLUMN "posts"."title" IS NULL"#]);
    let Some(db) = common::pg("mg_comments").await else {
        return;
    };
    let migrator = Migrator::new(
        &db,
        Migrations::new()
            .add(
                1,
                "base",
                F(|s| {
                    s.create_table("posts", |t| {
                        t.comment("A table with comment");
                        t.id().comment("Primary key comment");
                        t.string("title").null().comment("What it is called");
                        t.index("title").comment("Looks things up");
                    });
                }),
            )
            .add(
                2,
                "change",
                F(|s| {
                    s.change_table_comment("posts", Some("A table with comment"), Some("Edited"));
                    s.change_column_comment("posts", "title", Some("What it is called"), None);
                }),
            ),
    );
    migrator.up_to(1).await.unwrap();
    let table = db.schema().table("posts").await.unwrap().unwrap();
    assert_eq!(table.comment.as_deref(), Some("A table with comment"));
    assert_eq!(table.indexes[0].comment.as_deref(), Some("Looks things up"));
    assert_eq!(
        table.columns[0].comment.as_deref(),
        Some("Primary key comment")
    );
    migrator.up().await.unwrap();
    let table = db.schema().table("posts").await.unwrap().unwrap();
    assert_eq!(table.comment.as_deref(), Some("Edited"));
    assert_eq!(table.columns[1].comment, None);
    // Down swaps `from` and `to`.
    migrator.down(1).await.unwrap();
    let table = db.schema().table("posts").await.unwrap().unwrap();
    assert_eq!(table.comment.as_deref(), Some("A table with comment"));
    assert_eq!(
        table.columns[1].comment.as_deref(),
        Some("What it is called")
    );
    // The dump writes them back.
    let dump = db
        .dump_schema(&loco_orm::migrate::DumpOptions::new().only(&["posts"]))
        .await
        .unwrap()
        .render();
    assert!(
        dump.contains(r#"t.comment("A table with comment");"#),
        "{dump}"
    );
    assert!(
        dump.contains(r#"t.id().comment("Primary key comment");"#),
        "{dump}"
    );
}

// -- 4. validating a foreign key ------------------------------------------------------

#[tokio::test]
async fn guide_validate_foreign_key() {
    use loco_orm::reflect::Reflect;
    let base = || {
        F(|s| {
            s.create_table("rockets", |t| {
                t.id();
            });
            s.create_table("astronauts", |t| {
                t.id();
                t.bigint("rocket_id").null().index();
            });
            s.add_foreign_key("astronauts", "rockets").validate(false);
        })
    };
    for db in dbs("mg_validate_fk").await {
        let validated = |db: Db| async move {
            db.schema()
                .foreign_keys("astronauts")
                .await
                .unwrap()
                .first()
                .map(|k| k.validated)
        };
        let migrator = Migrator::new(
            &db,
            Migrations::new().add(1, "base", base()).add(
                2,
                "validate",
                F(|s| {
                    s.validate_foreign_key("astronauts", "rockets");
                }),
            ),
        );
        migrator.up_to(1).await.unwrap();
        // PostgreSQL holds the key unvalidated; SQLite has no such state.
        assert_eq!(
            validated(db.clone()).await,
            Some(db.dialect() != Dialect::Postgres)
        );
        migrator.up().await.unwrap();
        assert_eq!(validated(db.clone()).await, Some(true));
        // One the table does not have is a configuration error.
        let r = Migrator::new(
            &db,
            Migrations::new().add(1, "base", base()).add(
                9,
                "none",
                F(|s| {
                    s.validate_foreign_key("rockets", "astronauts");
                }),
            ),
        )
        .up_to(9)
        .await;
        assert!(r.is_err());
    }
}

// -- 5. bulk change_table -------------------------------------------------------------

#[tokio::test]
async fn guide_bulk_change_table() {
    let pg = plan(
        |s| {
            s.change_table_bulk("people", |t| {
                t.string("first").null();
                t.integer("age").null().default(0);
                t.remove("legacy");
            });
        },
        Dialect::Postgres,
    )
    .await;
    assert_eq!(pg.len(), 1, "{pg:?}");
    assert!(
        pg[0].starts_with(r#"ALTER TABLE "people" ADD COLUMN "first""#),
        "{pg:?}"
    );
    assert!(pg[0].contains(r#", DROP COLUMN "legacy""#), "{pg:?}");
    // SQLite has no bulk alter: one statement per call.
    let lite = plan(
        |s| {
            s.change_table_bulk("people", |t| {
                t.string("first").null();
                t.integer("age").null();
            });
        },
        Dialect::Sqlite,
    )
    .await;
    assert_eq!(lite.len(), 2, "{lite:?}");
    // `add_timestamps` is one statement on PostgreSQL.
    let ts = plan(|s| s.add_timestamps("people"), Dialect::Postgres).await;
    assert_eq!(ts.len(), 1, "{ts:?}");
    // The inverse of a bulk block is a bulk block.
    let down = plan_down(
        |s| {
            s.change_table_bulk("people", |t| {
                t.string("first").null();
                t.string("last").null();
            });
        },
        Dialect::Postgres,
    )
    .await;
    assert_eq!(down.len(), 1, "{down:?}");
    assert!(
        down[0].contains(r#"DROP COLUMN "last", DROP COLUMN "first""#),
        "{down:?}"
    );
    for db in dbs("mg_bulk").await {
        let migrator = Migrator::new(
            &db,
            Migrations::new()
                .add(
                    1,
                    "base",
                    F(|s| {
                        s.create_table("people", |t| {
                            t.id();
                        });
                    }),
                )
                .add(
                    2,
                    "bulk",
                    F(|s| {
                        s.change_table_bulk("people", |t| {
                            t.string("first").null();
                            t.string("last").null();
                            t.index("first");
                        });
                    }),
                ),
        );
        migrator.up().await.unwrap();
        raw::execute("INSERT INTO people (first, last) VALUES ('a', 'b')")
            .run()
            .on(&db)
            .await
            .unwrap();
        migrator.down(1).await.unwrap();
        assert!(raw::execute("INSERT INTO people (first) VALUES ('a')")
            .run()
            .on(&db)
            .await
            .is_err());
    }
}

// -- 6. table names, ledger, internal metadata ----------------------------------------

#[tokio::test]
async fn guide_table_names_and_metadata() {
    use loco_orm::reflect::Reflect;
    for db in dbs("mg_names").await {
        let names = TableNames::new("p_", "_s");
        let migrations = Migrations::new().add(
            1,
            "schools",
            F(|s| {
                s.create_table("schools", |t| {
                    t.id();
                });
                s.create_table("classes", |t| {
                    t.id();
                    t.references("school_id", "schools").foreign_key(true);
                });
            }),
        );
        let migrator = Migrator::new(&db, migrations)
            .table_names(&names)
            .environment("arunit");
        migrator.up().await.unwrap();
        assert_eq!(tables(&db).await, ["p_classes_s", "p_schools_s"]);
        // The key points at the affixed table, and its default name follows it.
        let keys = db.schema().foreign_keys("p_classes_s").await.unwrap();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].to_table, "p_schools_s");
        let indexes = db.schema().indexes("p_classes_s").await.unwrap();
        assert_eq!(indexes[0].name, "index_p_classes_s_on_school_id");
        // The environment is stored, and other keys live next to it.
        let metadata = InternalMetadata::new().named_with("p_", "_s");
        assert_eq!(
            metadata.get(&db, "environment").await.unwrap().as_deref(),
            Some("arunit")
        );
        metadata.set(&db, "foo", "bar").await.unwrap();
        assert_eq!(
            metadata.get(&db, "foo").await.unwrap().as_deref(),
            Some("bar")
        );
        // The same value leaves `updated_at` alone; another moves it.
        let at = metadata.updated_at(&db, "foo").await.unwrap();
        metadata.set(&db, "foo", "bar").await.unwrap();
        assert_eq!(metadata.updated_at(&db, "foo").await.unwrap(), at);
        metadata.set(&db, "foo", "baz").await.unwrap();
        assert_ne!(metadata.updated_at(&db, "foo").await.unwrap(), at);
        // Disabled, nothing is kept.
        let off = InternalMetadata::new().table("off_metadata").enabled(false);
        assert!(!off.table_exists(&db).await.unwrap());
        assert_eq!(off.get(&db, "environment").await.unwrap(), None);
        // The ledger names follow the affixes.
        assert_eq!(migrator.ledger_table_name(), "p_schema_migrations_s");
        assert_eq!(
            Migrator::new(&db, Migrations::new())
                .ledger_table("changed")
                .ledger_table_name(),
            "changed"
        );
    }
}
