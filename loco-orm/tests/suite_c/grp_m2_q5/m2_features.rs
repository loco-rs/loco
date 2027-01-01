//! Index and enum renames, migration timestamp validation, extensions and
//! schemas, validated checks in `change_table`, virtual tables, `INCLUDE` indexes, typed
//! reference keys, `create_table_as`, `force: :cascade`, `xml`, `primary_key_prefix` and the
//! migration filter. SQL snapshots are the text `Migrator::plan` gives per dialect (no
//! database needed); behaviour runs on SQLite always and PostgreSQL when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §130 is `guide_*` below.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use common::{dbs, sqlite, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrations, Migrator, PrimaryKeyPrefix};
use loco_orm::reflect::Reflect;
use loco_orm::{raw, Dialect, Error};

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

/// The error a plan on `dialect` returns.
async fn plan_error(f: fn(&mut Schema), dialect: Dialect) -> Error {
    let db = sqlite().await;
    Migrator::new(&db, Migrations::new().add(1, "m", F(f)))
        .plan(Direction::Up, dialect)
        .unwrap_err()
}

// -- 1. rename_index ------------------------------------------------------------------

#[tokio::test]
async fn rename_index_sql() {
    let pg = plan(
        |s| {
            s.add_index("tags", "name").name("old_idx");
            s.rename_index("tags", "old_idx", "new_idx");
        },
        Dialect::Postgres,
    )
    .await;
    // The table is not in the migrations: PostgreSQL renames by name.
    assert_eq!(pg[1], r#"ALTER INDEX "old_idx" RENAME TO "new_idx""#);
    // SQLite needs the definition to recreate the index, which only a replayed table gives.
    let err = plan_error(
        |s| s.rename_index("tags", "old_idx", "new_idx"),
        Dialect::Sqlite,
    )
    .await;
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
}

#[tokio::test]
async fn guide_rename_index() {
    for db in dbs("m2_rename_index").await {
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
                            t.boolean("live").null();
                        });
                        s.add_index("tags", "name").name("old_idx").where_("live");
                    }),
                )
                .add(
                    2,
                    "rename",
                    F(|s| s.rename_index("tags", "old_idx", "new_idx")),
                ),
        );
        migrator.up().await.unwrap();
        assert!(db
            .schema()
            .index_name_exists("tags", "new_idx")
            .await
            .unwrap());
        assert!(!db
            .schema()
            .index_name_exists("tags", "old_idx")
            .await
            .unwrap());
        // The predicate stays.
        let index = db
            .schema()
            .index_named("tags", "new_idx")
            .await
            .unwrap()
            .unwrap();
        assert!(index.where_clause.is_some(), "{index:?}");
        // The inverse swaps the names.
        migrator.down(1).await.unwrap();
        assert!(db
            .schema()
            .index_name_exists("tags", "old_idx")
            .await
            .unwrap());
        // An index the table lacks is a configuration error.
        let err = Migrator::new(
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
                .add(3, "missing", F(|s| s.rename_index("tags", "nope", "other"))),
        )
        .up()
        .await
        .unwrap_err();
        assert!(matches!(err, Error::Configuration(_)), "{err:?}");
    }
}

// -- 2. rename_enum ---------------------------------------------------------------------

#[tokio::test]
async fn enum_renames_are_postgres_steps() {
    let sql = plan(
        |s| {
            s.create_enum("dog_breed", ["retriever", "beagle"]);
            s.rename_enum("dog_breed", "breed");
            s.rename_enum_value("breed", "retriever", "lab");
        },
        Dialect::Postgres,
    )
    .await;
    assert_eq!(sql[1], r#"ALTER TYPE "dog_breed" RENAME TO "breed""#);
    assert_eq!(
        sql[2],
        r#"ALTER TYPE "breed" RENAME VALUE 'retriever' TO 'lab'"#
    );
    // SQLite has no enum types: nothing is sent.
    let sqlite = plan(
        |s| {
            s.create_enum("dog_breed", ["retriever", "beagle"]);
            s.rename_enum("dog_breed", "breed");
        },
        Dialect::Sqlite,
    )
    .await;
    assert!(sqlite.is_empty(), "{sqlite:?}");
    // A SQLite column holds the old text; renaming a value would leave it.
    let err = plan_error(
        |s| {
            s.create_enum("dog_breed", ["retriever"]);
            s.create_table("dogs", |t| {
                t.id();
                t.enum_native("breed", "dog_breed");
            });
            s.rename_enum_value("dog_breed", "retriever", "lab");
        },
        Dialect::Sqlite,
    )
    .await;
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
}

#[tokio::test]
async fn guide_rename_enum() {
    let Some(db) = common::pg("m2_rename_enum").await else {
        return;
    };
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "enums",
            F(|s| {
                s.create_enum("dog_breed", ["retriever", "beagle"]);
                s.create_table("dogs", |t| {
                    t.id();
                    t.enum_native("breed", "dog_breed");
                });
                s.rename_enum("dog_breed", "breed");
                s.rename_enum_value("breed", "retriever", "lab");
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let enums = db.schema().enums().await.unwrap();
    assert_eq!(enums.len(), 1);
    assert_eq!(enums[0].name, "breed");
    assert_eq!(enums[0].values, ["lab", "beagle"]);
}

// -- 3. timestamp validation ------------------------------------------------------------

#[tokio::test]
async fn migration_versions_are_checked_as_timestamps() {
    let db = sqlite().await;
    let version = |n: i64| Migrations::new().add(n, "test_migration", F(|_| {}));
    // 18 digits: past tomorrow's `YYYYMMDDHHMMSS` by construction.
    let err = Migrator::new(&db, version(201_801_010_101_010_000))
        .up()
        .await
        .unwrap_err();
    assert!(
        err.to_string()
            .starts_with("Invalid timestamp 201801010101010000 for migration file: test_migration"),
        "{err}"
    );
    assert!(matches!(err, Error::InvalidMigrationTimestamp { .. }));
    // A small number is fine (no lower bound); so is a timestamp a minute ahead.
    Migrator::new(&db, version(1)).up().await.unwrap();
    let ahead = (chrono::Utc::now() + chrono::Duration::minutes(1))
        .format("%Y%m%d%H%M%S")
        .to_string()
        .parse::<i64>()
        .unwrap();
    Migrator::new(&db, version(ahead)).up().await.unwrap();
    // A month ahead is not, unless validation or timestamps are off.
    let future = (chrono::Utc::now() + chrono::Months::new(1))
        .format("%Y%m%d%H%M%S")
        .to_string()
        .parse::<i64>()
        .unwrap();
    let err = Migrator::new(&db, version(future)).up().await.unwrap_err();
    assert!(
        matches!(err, Error::InvalidMigrationTimestamp { version, .. } if version == future),
        "{err:?}"
    );
    Migrator::new(&db, version(future))
        .validate_migration_timestamps(false)
        .up()
        .await
        .unwrap();
    let other = sqlite().await;
    Migrator::new(&other, version(future))
        .timestamped_migrations(false)
        .up()
        .await
        .unwrap();
}

// -- 4. extensions and schemas ------------------------------------------------------------

#[tokio::test]
async fn extensions_and_schemas_are_postgres_steps() {
    let sql = plan(
        |s| {
            s.enable_extension("hstore");
            s.disable_extension("hstore");
            s.disable_extension_cascade("hstore");
            s.create_schema("my_schema");
            s.rename_schema("my_schema", "other");
            s.drop_schema("my_schema");
        },
        Dialect::Postgres,
    )
    .await;
    assert_eq!(
        sql,
        [
            r#"CREATE EXTENSION IF NOT EXISTS "hstore""#,
            r#"DROP EXTENSION IF EXISTS "hstore""#,
            r#"DROP EXTENSION IF EXISTS "hstore" CASCADE"#,
            r#"CREATE SCHEMA "my_schema""#,
            r#"ALTER SCHEMA "my_schema" RENAME TO "other""#,
            r#"DROP SCHEMA "my_schema" CASCADE"#,
        ]
    );
    for f in [
        (|s: &mut Schema| s.enable_extension("hstore")) as fn(&mut Schema),
        |s| s.create_schema("x"),
        |s| s.rename_schema("x", "y"),
    ] {
        let err = plan_error(f, Dialect::Sqlite).await;
        assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
    }
}

#[tokio::test]
async fn schema_ddl_options_render_as_rails() {
    let sql = plan(
        |s| {
            s.create_schema_if_not_exists("a");
            s.create_schema_force("b");
            s.drop_schema_if_exists("c");
            s.rename_schema("d", "e");
        },
        Dialect::Postgres,
    )
    .await;
    assert_eq!(
        sql,
        [
            r#"CREATE SCHEMA IF NOT EXISTS "a""#,
            r#"DROP SCHEMA IF EXISTS "b" CASCADE"#,
            r#"CREATE SCHEMA "b""#,
            r#"DROP SCHEMA IF EXISTS "c" CASCADE"#,
            r#"ALTER SCHEMA "d" RENAME TO "e""#,
        ]
    );
    // Rails raises ArgumentError for both options; here the migration is invalid.
    let err = plan_error(|s| s.create_schema_with("x", true, true), Dialect::Postgres).await;
    assert!(
        err.to_string().contains("cannot be used simultaneously"),
        "{err}"
    );
    let err = plan_error(|s| s.rename_schema("x", "y"), Dialect::Sqlite).await;
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
}

#[tokio::test]
async fn schema_ddl_runs_on_postgres() {
    let Some(db) = common::pg("m2_schema_ddl").await else {
        return;
    };
    for n in ["ea_s3", "ea_s4"] {
        raw::execute(&format!("DROP SCHEMA IF EXISTS {n} CASCADE"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    Migrator::new(
        &db,
        Migrations::new()
            .add(1, "create", F(|s| s.create_schema("ea_s3")))
            .add(2, "again", F(|s| s.create_schema_if_not_exists("ea_s3")))
            .add(3, "force", F(|s| s.create_schema_force("ea_s3")))
            .add(4, "rename", F(|s| s.rename_schema("ea_s3", "ea_s4"))),
    )
    .up()
    .await
    .unwrap();
    let names = db.schema().schema_names().await.unwrap();
    assert!(names.contains(&"public".to_owned()), "{names:?}");
    assert!(names.contains(&"ea_s4".to_owned()), "{names:?}");
    assert!(!names.contains(&"ea_s3".to_owned()), "{names:?}");
    // a plain create of an existing schema fails; if_exists drops a missing one quietly
    let dup = Migrator::new(
        &db,
        Migrations::new().add(10, "dup", F(|s| s.create_schema("ea_s4"))),
    )
    .up()
    .await;
    assert!(dup.is_err());
    Migrator::new(
        &db,
        Migrations::new()
            .add(11, "drop", F(|s| s.drop_schema_if_exists("ea_s4")))
            .add(12, "drop-missing", F(|s| s.drop_schema_if_exists("ea_s4"))),
    )
    .up()
    .await
    .unwrap();
    assert!(!db
        .schema()
        .schema_names()
        .await
        .unwrap()
        .contains(&"ea_s4".to_owned()));
}

#[tokio::test]
async fn schema_qualified_tables_are_reflected_on_postgres() {
    let Some(db) = common::pg("m2_qualified_reflection").await else {
        return;
    };
    raw::execute("DROP SCHEMA IF EXISTS ea_q CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE SCHEMA ea_q CREATE TABLE things (id integer, name varchar(50))")
        .run()
        .on(&db)
        .await
        .unwrap();
    let t = db.schema().table("ea_q.things").await.unwrap().unwrap();
    let cols: Vec<_> = t.columns.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(cols, ["id", "name"]);
    // unqualified, the table is not in `current_schema()`
    assert!(db.schema().table("things").await.unwrap().is_none());
    assert!(db.schema().table("nope.things").await.unwrap().is_none());
    raw::execute("DROP SCHEMA IF EXISTS ea_q CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn guide_extensions_and_schemas() {
    let Some(db) = common::pg("m2_extensions").await else {
        return;
    };
    // An extension that is there before the migration would stay after its `down`.
    for sql in [
        "DROP SCHEMA IF EXISTS m2_schema CASCADE",
        "DROP EXTENSION IF EXISTS citext CASCADE",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "schemas",
            F(|s| {
                s.enable_extension("citext");
                s.create_schema("m2_schema");
                s.create_table("m2_schema.values", |t| {
                    t.id();
                    t.integer("value").null();
                });
                s.add_index("m2_schema.values", "value");
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    // Installed in a schema other than the test's own, so it is named `schema.citext`.
    assert!(db.schema().extension_enabled("citext").await.unwrap());
    // The dump names the extension in the DSL.
    let dump = db
        .dump_schema(&loco_orm::migrate::DumpOptions::new())
        .await
        .unwrap()
        .render();
    assert!(
        dump.contains(r#"citext");"#) && dump.contains("s.enable_extension("),
        "{dump}"
    );
    // `down` undoes the schema and the extension.
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "schemas",
            F(|s| {
                s.enable_extension("citext");
                s.create_schema("m2_schema");
                s.create_table("m2_schema.values", |t| {
                    t.id();
                    t.integer("value").null();
                });
                s.add_index("m2_schema.values", "value");
            }),
        ),
    )
    .down(1)
    .await
    .unwrap();
    assert!(!db.schema().extension_enabled("citext").await.unwrap());
}

// -- 5. validated checks ----------------------------------------------------------------

#[tokio::test]
async fn guide_validate_check_in_change_table() {
    let Some(db) = common::pg("m2_validate_check").await else {
        return;
    };
    let migrator = Migrator::new(
        &db,
        Migrations::new()
            .add(
                1,
                "base",
                F(|s| {
                    s.create_table("trades", |t| {
                        t.id();
                        t.integer("quantity").null();
                    });
                }),
            )
            .add(
                2,
                "not_valid",
                F(|s| {
                    s.change_table("trades", |t| {
                        t.check_constraint_not_valid("quantity_check", "quantity > 0");
                    });
                }),
            )
            .add(
                3,
                "validate",
                F(|s| {
                    s.change_table("trades", |t| t.validate_check_constraint("quantity_check"));
                }),
            ),
    );
    migrator.up_to(2).await.unwrap();
    let checks = db.schema().check_constraints("trades").await.unwrap();
    assert!(checks.iter().any(|c| !c.validated), "{checks:?}");
    migrator.up().await.unwrap();
    let checks = db.schema().check_constraints("trades").await.unwrap();
    assert!(checks.iter().all(|c| c.validated), "{checks:?}");
}

// -- 6. virtual tables ------------------------------------------------------------------

#[tokio::test]
async fn guide_virtual_tables() {
    let db = sqlite().await;
    let migrator = Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "search",
            F(|s| {
                s.create_virtual_table(
                    "searchables",
                    "fts5",
                    ["content", "meta UNINDEXED", "tokenize='porter ascii'"],
                );
            }),
        ),
    );
    migrator.up().await.unwrap();
    raw::execute("INSERT INTO searchables (content, meta) VALUES ('running dogs', 'x')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let hits: Vec<(String,)> =
        raw::query("SELECT content FROM searchables WHERE searchables MATCH 'run'")
            .all()
            .on(&db)
            .await
            .unwrap();
    assert_eq!(hits, [("running dogs".to_owned(),)]);
    // The dump names the virtual table, not the tables FTS5 keeps beside it.
    let dump = db
        .dump_schema(&loco_orm::migrate::DumpOptions::new())
        .await
        .unwrap()
        .render();
    assert!(
        dump.contains(
            r#"s.create_virtual_table("searchables", "fts5", ["content", "meta UNINDEXED", "tokenize='porter ascii'"]);"#
        ),
        "{dump}"
    );
    assert!(!dump.contains("searchables_data"), "{dump}");
    assert_eq!(db.schema().tables().await.unwrap(), ["schema_migrations"]);
    // The inverse is `drop_virtual_table_with` of the same definition.
    migrator.down(1).await.unwrap();
    assert!(!db.schema().table_exists("searchables").await.unwrap());
    // PostgreSQL has no virtual tables.
    let err = plan_error(
        |s| s.create_virtual_table("searchables", "fts5", ["content"]),
        Dialect::Postgres,
    )
    .await;
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
    // A bare drop has no definition to go back to.
    let err = Migrations::new()
        .add(1, "bare", F(|s| s.drop_virtual_table("searchables")))
        .check_reversible()
        .unwrap_err();
    assert!(matches!(err, Error::Irreversible { .. }), "{err:?}");
}

// -- 7. INCLUDE indexes ------------------------------------------------------------------

#[tokio::test]
async fn include_indexes_are_postgres() {
    let sql = plan(
        |s| {
            s.create_table("testings", |t| {
                t.id();
                t.string("foo").null();
                t.string("last_name").null();
            });
            s.add_index("testings", "last_name")
                .include("foo")
                .where_("foo = 'x'");
        },
        Dialect::Postgres,
    )
    .await;
    assert!(
        sql.iter()
            .any(|l| l.contains(r#"("last_name") INCLUDE ("foo") WHERE foo = 'x'"#)),
        "{sql:?}"
    );
    let err = plan_error(
        |s| {
            s.create_table("testings", |t| {
                t.id();
                t.string("foo").null();
            });
            s.add_index("testings", "foo").include("foo");
        },
        Dialect::Sqlite,
    )
    .await;
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
}

#[tokio::test]
async fn guide_include_index_reflects() {
    let Some(db) = common::pg("m2_include").await else {
        return;
    };
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "idx",
            F(|s| {
                s.create_table("testings", |t| {
                    t.id();
                    t.string("foo").null();
                    t.string("bar").null();
                    t.string("last_name").null();
                    t.index("last_name").include(["foo", "bar"]);
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let indexes = db.schema().indexes("testings").await.unwrap();
    assert_eq!(indexes[0].columns, ["last_name"]);
    assert_eq!(indexes[0].include, ["foo", "bar"]);
}

// -- 8. typed reference keys ----------------------------------------------------------------

#[tokio::test]
async fn guide_reference_key_type() {
    for db in dbs("m2_reference_key").await {
        Migrator::new(
            &db,
            Migrations::new().add(
                1,
                "refs",
                F(|s| {
                    s.create_table("users", |t| {
                        t.id();
                    });
                    s.create_table("taggings", |t| {
                        t.id();
                    });
                    s.add_reference("taggings", "user_id", "users")
                        .null()
                        .foreign_key(false)
                        .key(|c| {
                            c.string();
                        });
                    s.change_table("taggings", |t| {
                        t.morph("taggable").null().key(|c| {
                            c.small_integer();
                        });
                    });
                }),
            ),
        )
        .up()
        .await
        .unwrap();
        let user = db
            .schema()
            .column("taggings", "user_id")
            .await
            .unwrap()
            .unwrap();
        assert!(
            user.sql_type.to_lowercase().contains("char")
                || user.sql_type.to_lowercase().contains("text"),
            "{}",
            user.sql_type
        );
        let id = db
            .schema()
            .column("taggings", "taggable_id")
            .await
            .unwrap()
            .unwrap();
        assert!(
            id.sql_type.to_lowercase().contains("smallint"),
            "{}",
            id.sql_type
        );
        let kind = db
            .schema()
            .column("taggings", "taggable_type")
            .await
            .unwrap()
            .unwrap();
        assert!(!kind.sql_type.contains("(2)"), "{}", kind.sql_type);
    }
}

// -- 9. create_table_as --------------------------------------------------------------------

#[tokio::test]
async fn guide_create_table_as() {
    for db in dbs("m2_table_as").await {
        Migrator::new(
            &db,
            Migrations::new().add(
                1,
                "people",
                F(|s| {
                    s.create_table("people", |t| {
                        t.id();
                        t.string("first_name").null();
                    });
                }),
            ),
        )
        .up()
        .await
        .unwrap();
        raw::execute("INSERT INTO people (id, first_name) VALUES (1, 'David'), (2, 'Eileen')")
            .run()
            .on(&db)
            .await
            .unwrap();
        let migrator = Migrator::new(
            &db,
            Migrations::new().add(
                2,
                "copy",
                F(|s| {
                    s.create_table_as("first_person", "SELECT id FROM people WHERE id = 1");
                }),
            ),
        );
        migrator.up().await.unwrap();
        let ids: Vec<(i64,)> = raw::query("SELECT * FROM first_person")
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(ids, [(1,)]);
        // The inverse drops it.
        migrator.down(1).await.unwrap();
        assert!(!db.schema().table_exists("first_person").await.unwrap());
    }
}

// -- 10. force: :cascade ----------------------------------------------------------------------

#[tokio::test]
async fn force_cascade_is_postgres_cascade() {
    let pg = plan(
        |s| {
            s.create_table_force_cascade("trains", |t| {
                t.id();
            });
        },
        Dialect::Postgres,
    )
    .await;
    assert_eq!(pg[0], r#"DROP TABLE IF EXISTS "trains" CASCADE"#);
    let sqlite = plan(
        |s| {
            s.create_table_force_cascade("trains", |t| {
                t.id();
            });
        },
        Dialect::Sqlite,
    )
    .await;
    assert_eq!(sqlite[0], r#"DROP TABLE IF EXISTS "trains""#);
}

#[tokio::test]
async fn guide_force_cascade() {
    let Some(db) = common::pg("m2_force_cascade").await else {
        return;
    };
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "trains",
            F(|s| {
                s.create_table("trains", |t| {
                    t.id();
                });
                s.create_table("wagons", |t| {
                    t.id();
                    t.references("train_id", "trains").null().foreign_key(false);
                });
                s.add_foreign_key("wagons", "trains");
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    // `force: true` cannot drop a table a key points at; `:cascade` can.
    let err = Migrator::new(
        &db,
        Migrations::new().add(
            2,
            "force",
            F(|s| {
                s.create_table_force("trains", |t| {
                    t.id();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap_err();
    // PostgreSQL's `DependentObjectsStillExist`.
    assert!(
        matches!(&err, Error::Database(e) if e.code.as_deref() == Some("2BP01")),
        "{err:?}"
    );
    Migrator::new(
        &db,
        Migrations::new().add(
            3,
            "cascade",
            F(|s| {
                s.create_table_force_cascade("trains", |t| {
                    t.id();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    assert!(db.schema().foreign_keys("wagons").await.unwrap().is_empty());
}

// -- 11. xml columns -------------------------------------------------------------------------------

#[tokio::test]
async fn xml_columns_are_postgres() {
    let sql = plan(
        |s| {
            s.create_table("docs", |t| {
                t.id();
                t.xml("body").null();
            });
        },
        Dialect::Postgres,
    )
    .await;
    assert!(sql[0].contains(r#""body" xml"#), "{sql:?}");
    let err = plan_error(
        |s| {
            s.create_table("docs", |t| {
                t.id();
                t.xml("body").null();
            });
        },
        Dialect::Sqlite,
    )
    .await;
    assert!(matches!(err, Error::Unsupported { .. }), "{err:?}");
}

// -- 12. primary_key_prefix -----------------------------------------------------------------------

#[tokio::test]
async fn guide_primary_key_prefix() {
    for db in dbs("m2_key_prefix").await {
        Migrator::new(
            &db,
            Migrations::new().add(
                1,
                "keys",
                F(|s| {
                    s.primary_key_prefix(PrimaryKeyPrefix::TableNameWithUnderscore);
                    s.create_table("testings", |t| {
                        t.id();
                    });
                    s.primary_key_prefix(PrimaryKeyPrefix::TableName);
                    s.create_table("things", |t| {
                        t.id();
                    });
                    s.primary_key_prefix(PrimaryKeyPrefix::Id);
                    s.create_table("plain", |t| {
                        t.id();
                    });
                }),
            ),
        )
        .up()
        .await
        .unwrap();
        assert_eq!(
            db.schema().primary_key("testings").await.unwrap(),
            ["testing_id"]
        );
        assert_eq!(
            db.schema().primary_key("things").await.unwrap(),
            ["thingid"]
        );
        assert_eq!(db.schema().primary_key("plain").await.unwrap(), ["id"]);
        // The ledger's key is `version` whatever the prefix says.
        assert_eq!(
            db.schema().primary_key("schema_migrations").await.unwrap(),
            ["version"]
        );
    }
}

// -- 13. the migration filter ------------------------------------------------------------------------

#[tokio::test]
async fn guide_migration_filter() {
    for db in dbs("m2_filter").await {
        let migrator = Migrator::new(
            &db,
            Migrations::new()
                .add(
                    0,
                    "people",
                    F(|s| {
                        s.create_table("people", |t| {
                            t.id();
                            t.string("first_name").null();
                        });
                    }),
                )
                .add(
                    1,
                    "valid_people_have_last_names",
                    F(|s| {
                        s.add_column("people", "last_name", |c| {
                            c.string().null();
                        });
                    }),
                )
                .add(
                    2,
                    "we_need_reminders",
                    F(|s| {
                        s.create_table("reminders", |t| {
                            t.id();
                        });
                    }),
                ),
        );
        migrator
            .up_matching(|_, name| name == "people")
            .await
            .unwrap();
        let only_first = |_: i64, name: &str| name == "valid_people_have_last_names";
        migrator.up_matching(only_first).await.unwrap();
        assert!(db
            .schema()
            .column_exists("people", "last_name")
            .await
            .unwrap());
        assert!(!db.schema().table_exists("reminders").await.unwrap());
        migrator.down_matching(only_first).await.unwrap();
        assert!(!db
            .schema()
            .column_exists("people", "last_name")
            .await
            .unwrap());
        assert!(!db.schema().table_exists("reminders").await.unwrap());
    }
}

#[tokio::test]
async fn rename_schema_moves_its_tables_and_reverses() {
    let Some(db) = common::pg("m2_rename_schema").await else {
        return;
    };
    for s in ["m2_rs_old", "m2_rs_new"] {
        raw::execute(&format!("DROP SCHEMA IF EXISTS {s} CASCADE"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    let migrations = || {
        Migrations::new()
            .add(
                1,
                "make",
                F(|s| {
                    s.create_schema("m2_rs_old");
                    s.create_table("m2_rs_old.items", |t| {
                        t.id();
                    });
                }),
            )
            .add(
                2,
                "rename",
                F(|s| s.rename_schema("m2_rs_old", "m2_rs_new")),
            )
    };
    Migrator::new(&db, migrations()).up().await.unwrap();
    raw::execute("INSERT INTO m2_rs_new.items DEFAULT VALUES")
        .run()
        .on(&db)
        .await
        .unwrap();
    let old = raw::execute("INSERT INTO m2_rs_old.items DEFAULT VALUES")
        .run()
        .on(&db)
        .await;
    assert!(old.is_err(), "the old schema name is gone");
    Migrator::new(&db, migrations()).down(1).await.unwrap();
    raw::execute("INSERT INTO m2_rs_old.items DEFAULT VALUES")
        .run()
        .on(&db)
        .await
        .unwrap();
    Migrator::new(&db, migrations()).down(1).await.unwrap();
}

mod qualified {
    use loco_orm::prelude::*;

    #[model(table_name = "ea_qm.things")]
    pub struct Thing {
        pub id: Id<Thing>,
        pub name: String,
    }
}

#[tokio::test]
async fn schema_qualified_model_filters_and_plucks() {
    use loco_orm::prelude::*;
    use qualified::Thing;
    let Some(db) = common::pg("m2_qualified_model").await else {
        return;
    };
    raw::execute("DROP SCHEMA IF EXISTS ea_qm CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE SCHEMA ea_qm CREATE TABLE things (id bigserial primary key, name varchar(50))",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    raw::execute("INSERT INTO ea_qm.things (name) VALUES ('thing1'), ('thing2')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let sql = Thing::query()
        .filter(Thing::name.eq("thing1"))
        .to_sql(loco_orm::Dialect::Postgres)
        .unwrap();
    assert_eq!(
        sql,
        r#"SELECT "ea_qm"."things"."id", "ea_qm"."things"."name" FROM "ea_qm"."things" WHERE "ea_qm"."things"."name" = $1"#
    );
    let names: Vec<String> = Thing::query()
        .filter(Thing::name.eq("thing1"))
        .select(Thing::name)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(names, ["thing1"]);
    raw::execute("DROP SCHEMA IF EXISTS ea_qm CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test]
async fn schema_search_path_resolves_unqualified_names() {
    use loco_orm::{ConnectOptions, Db};
    let Ok(url) = crate::common::pg_server_url() else {
        // SQLite has no schemas: the option is rejected at connect.
        let err =
            Db::connect_with(ConnectOptions::new("sqlite::memory:").schema_search_path(&["a"]))
                .await
                .expect_err("unsupported");
        assert!(matches!(err, Error::Unsupported { .. }));
        return;
    };
    let admin = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP SCHEMA IF EXISTS ea_sp CASCADE",
        "CREATE SCHEMA ea_sp CREATE TABLE things (id integer, name varchar(50))",
    ] {
        raw::execute(sql).run().on(&admin).await.unwrap();
    }
    // Without the path the table is invisible; with it, reflection finds it unqualified.
    assert!(admin.schema().table("things").await.unwrap().is_none());
    let db =
        Db::connect_with(ConnectOptions::new(url.clone()).schema_search_path(&["ea_sp", "public"]))
            .await
            .unwrap();
    let t = db.schema().table("things").await.unwrap().unwrap();
    assert_eq!(t.columns.len(), 2);
    // An empty list is ignored (Rails' nil): the server default stays.
    let db = Db::connect_with(ConnectOptions::new(url.clone()).schema_search_path(&[]))
        .await
        .unwrap();
    assert!(db.schema().table("things").await.unwrap().is_none());
    // The migration helper sets the path on the migrating connection.
    let db = common::pg("m2_sp_migration").await.unwrap();
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "path",
            F(|s| {
                // keep the schema holding `schema_migrations` reachable
                s.set_schema_search_path(&["ea_sp", "m2_sp_migration"]);
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    raw::execute("DROP SCHEMA IF EXISTS ea_sp CASCADE")
        .run()
        .on(&admin)
        .await
        .unwrap();
}

/// Rails `schema_test.rb`: index, foreign-key, rename and join-table operations on
/// schema-qualified and pre-quoted table names.
#[tokio::test]
async fn schema_qualified_migration_operations_on_postgres() {
    use loco_orm::Db;
    let Ok(url) = crate::common::pg_server_url() else {
        return;
    };
    let admin = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP SCHEMA IF EXISTS ea_q1 CASCADE",
        "DROP SCHEMA IF EXISTS ea_q2 CASCADE",
        "CREATE SCHEMA ea_q1",
        "CREATE SCHEMA ea_q2",
        r#"CREATE TABLE ea_q1."things.table" (id integer primary key, name varchar(50))"#,
        r#"CREATE TABLE ea_q1."Things" (id integer primary key, name varchar(50))"#,
        "CREATE TABLE ea_q1.things (id integer primary key, name varchar(50))",
        "CREATE TABLE ea_q2.things (id integer primary key, name varchar(50))",
        "CREATE TABLE ea_q1.posts (id integer primary key)",
        "CREATE TABLE ea_q1.comments (id integer primary key)",
        "CREATE TABLE ea_q1.trains (id integer primary key)",
        "CREATE TABLE ea_q2.trains (id integer primary key)",
        "CREATE TABLE ea_q1.wagons (id integer primary key, train_id integer)",
    ] {
        raw::execute(sql).run().on(&admin).await.unwrap();
    }
    let db = common::pg("m2_qualified_ops").await.unwrap();
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "qualified",
            F(|s| {
                s.add_index("ea_q1.things", "name").name("things_Index");
                s.add_index(r#"ea_q1."things.table""#, "name");
                s.add_index(r#"ea_q1."Things""#, "name");
                s.add_foreign_key("ea_q1.wagons", "ea_q1.trains")
                    .column("train_id");
                s.rename_index("ea_q1.things", "things_Index", "things_renamed");
                s.add_foreign_key("ea_q1.wagons", "ea_q2.trains")
                    .column("train_id")
                    .name("fk_other_schema");
                s.add_index("ea_q2.things", "name").name("things_Index");
                s.remove_index("ea_q2.things", "name").name("things_Index");
                s.rename_table("ea_q1.comments", "ea_q1.remarks");
                s.create_join_table("ea_q1.posts", "ea_q1.remarks", |_| {});
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let schema = admin.schema();
    assert!(schema
        .index_name_exists("ea_q1.things", "things_renamed")
        .await
        .unwrap());
    assert!(!schema
        .index_name_exists("ea_q1.things", "things_Index")
        .await
        .unwrap());
    assert!(schema
        .index_exists(r#"ea_q1."things.table""#, &["name"])
        .await
        .unwrap());
    assert!(schema
        .index_exists(r#"ea_q1."Things""#, &["name"])
        .await
        .unwrap());
    assert!(schema.table_exists("ea_q1.remarks").await.unwrap());
    assert!(!schema.table_exists("ea_q1.comments").await.unwrap());
    assert!(schema
        .foreign_key_exists("ea_q1.wagons", "ea_q1.trains")
        .await
        .unwrap());
    assert!(schema.table_exists("ea_q1.posts_remarks").await.unwrap());
    let join = schema.table("ea_q1.posts_remarks").await.unwrap().unwrap();
    let mut cols: Vec<_> = join.columns.iter().map(|c| c.name.clone()).collect();
    cols.sort();
    assert_eq!(cols, ["post_id", "remark_id"]);
    for sql in ["DROP SCHEMA ea_q1 CASCADE", "DROP SCHEMA ea_q2 CASCADE"] {
        raw::execute(sql).run().on(&admin).await.unwrap();
    }
}
