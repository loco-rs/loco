//! Unit R1 (D77): Rails index names and identifier limits, column precision and
//! `timestamps()` options, foreign key options (deferrable immediate, `validate`,
//! `if_not_exists` / `if_exists`, inferred columns), removals inside `change_table`,
//! `morph` options, and the errors for a missing object. SQLite always, Postgres
//! with `ORM_PG_URL`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

#[path = "w4_support/common.rs"]
mod common;

use common::{dbs, round_trip, snapshot, two, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{identifier_limit, index_name, Direction, Migrations, Migrator};
use loco_orm::{raw, Db, Dialect, Error};

fn base(s: &mut Schema) {
    s.create_table("authors", |t| {
        t.id();
        t.string("name");
    });
    s.create_table("posts", |t| {
        t.id();
        t.big_integer("author_id").null();
        t.string("title");
        t.integer("votes").default(0);
    });
}

/// The SQL of migration 2 (`op`) going up, on `dialect`.
async fn plan(op: fn(&mut Schema), dialect: Dialect) -> Vec<String> {
    let db = common::sqlite().await;
    let migrator = Migrator::new(&db, two(F(base), F(op)));
    let all = migrator.plan(Direction::Up, dialect).unwrap();
    let first = Migrator::new(&db, Migrations::new().add(1, "base", F(base)))
        .plan(Direction::Up, dialect)
        .unwrap();
    all[first.len()..]
        .iter()
        .filter(|l| !l.starts_with("--"))
        .cloned()
        .collect()
}

/// Apply `base`, then `op`; the error `op` fails with.
async fn failure(db: &Db, op: fn(&mut Schema)) -> Error {
    let migrator = Migrator::new(db, two(F(base), F(op)));
    migrator.up_to(1).await.unwrap();
    migrator.up().await.expect_err("the migration should fail")
}

fn has(lines: &[String], needle: &str) -> bool {
    lines.iter().any(|l| l.contains(needle))
}

// ---------------------------------------------------------------------------
// 1. Index names and identifier limits

#[test]
fn index_names_are_rails() {
    assert_eq!(
        index_name("posts", &["author_id".to_owned(), "title".to_owned()], None),
        "index_posts_on_author_id_and_title"
    );
    // Over 62 bytes: `idx_on_<columns>` cut to 51 bytes, `_`, ten hex digits.
    let columns = ["foo", "bar", "first_name", "last_name", "administrator"].map(str::to_owned);
    assert_eq!(
        index_name("testings", &columns, None),
        "idx_on_foo_bar_first_name_last_name_administrator_5939248142"
    );
    assert_eq!(identifier_limit(Dialect::Postgres), 63);
    assert_eq!(identifier_limit(Dialect::Sqlite), 64);
}

#[tokio::test]
async fn index_sql_uses_the_rails_name() {
    fn op(s: &mut Schema) {
        s.add_index("posts", ["author_id", "title"]).unique();
        s.add_index("posts", "votes").if_not_exists();
    }
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        assert_eq!(
            plan(op, dialect).await,
            [
                "CREATE UNIQUE INDEX \"index_posts_on_author_id_and_title\" ON \"posts\" \
                 (\"author_id\", \"title\")",
                // `if_not_exists` is decided from the migrations: `posts` has no such
                // index yet, so it is created, still with `IF NOT EXISTS` as Rails writes
                // it (an index made outside the migrations is then no error).
                "CREATE INDEX IF NOT EXISTS \"index_posts_on_votes\" ON \"posts\" (\"votes\")",
            ],
            "{dialect:?}"
        );
    }
}

#[tokio::test]
async fn renaming_a_column_or_table_renames_derived_index_names() {
    for db in dbs("r1_rename_index").await {
        let migrations = Migrations::new()
            .add(1, "base", F(base))
            .add(
                2,
                "index",
                F(|s| {
                    s.add_index("posts", "title");
                    s.add_index("posts", "votes").name("by_votes");
                }),
            )
            .add(
                3,
                "column",
                F(|s| s.rename_column("posts", "title", "name")),
            )
            .add(4, "table", F(|s| s.rename_table("posts", "articles")));
        let migrator = Migrator::new(&db, migrations);
        migrator.up_to(3).await.unwrap();
        let lines = snapshot(&db).await;
        assert!(has(&lines, "index_posts_on_name"), "{lines:?}");
        assert!(!has(&lines, "index_posts_on_title"), "{lines:?}");
        migrator.up().await.unwrap();
        let lines = snapshot(&db).await;
        assert!(has(&lines, "index_articles_on_name"), "{lines:?}");
        // A name the migration chose is kept.
        assert!(has(&lines, "by_votes"), "{lines:?}");
        migrator.down(2).await.unwrap();
        let lines = snapshot(&db).await;
        assert!(has(&lines, "index_posts_on_title"), "{lines:?}");
    }
}

#[tokio::test]
async fn names_over_the_dialect_limit_are_refused() {
    fn sixty_four(s: &mut Schema) {
        s.add_index("posts", "title").name(&"x".repeat(64));
    }
    fn sixty_five(s: &mut Schema) {
        s.add_index("posts", "title").name(&"x".repeat(65));
    }
    for db in dbs("r1_limit").await {
        let e = failure(&db, sixty_five).await;
        assert!(matches!(e, Error::Configuration(_)), "{e:?}");
        let migrator = Migrator::new(&db, two(F(base), F(sixty_four)));
        let r = migrator.up().await;
        match db.dialect() {
            // PostgreSQL identifiers are 63 bytes.
            Dialect::Postgres => {
                assert!(matches!(r, Err(Error::Configuration(_))), "{r:?}");
            }
            _ => {
                r.unwrap();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 2. Precision, timestamps options, unbounded decimals

#[tokio::test]
async fn precision_and_timestamps_options_sql() {
    fn op(s: &mut Schema) {
        s.create_table("events", |t| {
            t.id();
            t.datetime("at");
            t.datetime("plain").precision(None);
            t.timestamp("seen").precision(3).null();
            t.decimal_unbounded("e");
            t.timestamps().null().precision(0);
        });
    }
    assert_eq!(
        plan(op, Dialect::Sqlite).await,
        [
            "CREATE TABLE \"events\" (\"id\" integer PRIMARY KEY AUTOINCREMENT NOT NULL, \
          \"at\" datetime(6) NOT NULL, \"plain\" datetime NOT NULL, \"seen\" datetime(3), \
          \"e\" decimal NOT NULL, \"created_at\" datetime(0), \
          \"updated_at\" datetime(0))"
        ]
    );
    assert_eq!(
        plan(op, Dialect::Postgres).await,
        [
            "CREATE TABLE \"events\" ( \"id\" bigserial PRIMARY KEY, \"at\" timestamp(6) NOT NULL, \"plain\" timestamp NOT NULL, \
          \"seen\" timestamp(3) with time zone NULL, \"e\" numeric NOT NULL, \
          \"created_at\" timestamp(0) NULL, \
          \"updated_at\" timestamp(0) NULL )"
        ]
    );
    for db in dbs("r1_precision").await {
        round_trip(&db, F(base), F(op)).await;
    }
}

#[tokio::test]
async fn precision_on_another_type_is_refused() {
    fn op(s: &mut Schema) {
        s.add_column("posts", "n", |c| {
            c.integer().precision(3);
        });
    }
    for db in dbs("r1_precision_misuse").await {
        let e = failure(&db, op).await;
        assert!(matches!(e, Error::Configuration(_)), "{e:?}");
        assert!(e.to_string().contains("precision()"), "{e}");
    }
}

#[tokio::test]
async fn a_column_defined_twice_is_refused() {
    fn twice(s: &mut Schema) {
        s.create_table("things", |t| {
            t.id();
            t.string("name");
            t.integer("name");
        });
    }
    fn key(s: &mut Schema) {
        s.create_table("things", |t| {
            t.id();
            t.string("id");
        });
    }
    for db in dbs("r1_twice").await {
        let e = failure(&db, twice).await;
        assert!(matches!(e, Error::Configuration(_)), "{e:?}");
        assert!(
            e.to_string().contains("already defined column 'name'"),
            "{e}"
        );
    }
    let db = common::sqlite().await;
    let e = failure(&db, key).await;
    assert!(
        e.to_string()
            .contains("redefine the primary key column 'id'"),
        "{e}"
    );
}

// ---------------------------------------------------------------------------
// 3. Foreign keys

#[tokio::test]
async fn foreign_key_options_sql() {
    fn op(s: &mut Schema) {
        s.add_foreign_key_to("posts", "authors")
            .deferrable_immediate()
            .validate(false);
    }
    assert_eq!(
        plan(op, Dialect::Postgres).await,
        [
            "ALTER TABLE \"posts\" ADD CONSTRAINT \"fk_rails_04d13ef8c7\" FOREIGN KEY \
          (\"author_id\") REFERENCES \"authors\" (\"id\") DEFERRABLE INITIALLY IMMEDIATE NOT VALID"
        ]
    );
    // SQLite rebuilds the table with the key inline; it has no NOT VALID.
    let sqlite = plan(op, Dialect::Sqlite).await;
    assert!(
        sqlite[0].ends_with(
            "CONSTRAINT \"fk_rails_04d13ef8c7\" FOREIGN KEY (\"author_id\") REFERENCES \
             \"authors\" (\"id\") DEFERRABLE INITIALLY IMMEDIATE)"
        ),
        "{sqlite:?}"
    );
    for db in dbs("r1_fk_options").await {
        round_trip(&db, F(base), F(op)).await;
    }
}

#[tokio::test]
async fn deferrable_foreign_keys_defer_on_both_dialects() {
    fn op(s: &mut Schema) {
        s.add_foreign_key("posts", "author_id", "authors", "id")
            .deferrable();
    }
    for db in dbs("r1_fk_deferred").await {
        Migrator::new(&db, two(F(base), F(op))).up().await.unwrap();
        // The parent row arrives after the child, inside one transaction.
        let tx = db.begin().await.unwrap();
        raw::execute("INSERT INTO posts (author_id, title) VALUES (7, 't')")
            .run(&tx)
            .await
            .unwrap();
        raw::execute("INSERT INTO authors (id, name) VALUES (7, 'a')")
            .run(&tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
    }
}

#[tokio::test]
async fn inferred_foreign_key_round_trips_and_removes() {
    fn add(s: &mut Schema) {
        s.add_foreign_key_to("posts", "authors");
    }
    for db in dbs("r1_fk_inferred").await {
        round_trip(&db, F(base), F(add)).await;
        let migrations = Migrations::new()
            .add(1, "base", F(base))
            .add(2, "add", F(add))
            .add(
                3,
                "remove",
                F(|s| {
                    s.change_table("posts", |t| {
                        t.remove_foreign_key_to("authors");
                    });
                }),
            );
        let migrator = Migrator::new(&db, migrations);
        migrator.up_to(1).await.unwrap();
        let before = snapshot(&db).await;
        migrator.up().await.unwrap();
        assert_eq!(snapshot(&db).await, before, "{:?}", db.dialect());
        // Reverting the removal adds the key back.
        migrator.down(1).await.unwrap();
        assert_ne!(snapshot(&db).await, before, "{:?}", db.dialect());
    }
}

#[tokio::test]
async fn if_not_exists_and_if_exists_skip() {
    fn op(s: &mut Schema) {
        s.add_foreign_key_to("posts", "authors");
        s.add_foreign_key_to("posts", "authors").if_not_exists();
        s.remove_foreign_key_to("posts", "authors");
        s.remove_foreign_key_to("posts", "authors").if_exists();
        s.remove_index("posts", "title").if_exists();
        s.remove_check_if_exists("posts", "votes_positive", "votes >= 0");
    }
    for db in dbs("r1_if_exists").await {
        let migrator = Migrator::new(&db, two(F(base), F(op)));
        migrator.up_to(1).await.unwrap();
        let before = snapshot(&db).await;
        migrator.up().await.unwrap();
        assert_eq!(snapshot(&db).await, before, "{:?}", db.dialect());
    }
}

#[tokio::test]
async fn removing_a_missing_object_is_a_configuration_error() {
    let cases: [fn(&mut Schema); 3] = [
        |s| {
            s.remove_foreign_key_to("posts", "authors");
        },
        |s| {
            s.remove_index("posts", "title");
        },
        |s| s.remove_check("posts", "votes_positive", "votes >= 0"),
    ];
    for (n, op) in cases.into_iter().enumerate() {
        for db in dbs(&format!("r1_missing_{n}")).await {
            let e = failure(&db, op).await;
            assert!(matches!(e, Error::Configuration(_)), "{n}: {e:?}");
        }
    }
}

#[tokio::test]
async fn a_missing_table_is_a_database_error() {
    fn op(s: &mut Schema) {
        s.add_check("nowhere", "positive", "n > 0");
    }
    for db in dbs("r1_missing_table").await {
        let e = failure(&db, op).await;
        assert!(matches!(e, Error::Database { .. }), "{e:?}");
    }
}

#[tokio::test]
async fn mismatched_key_sizes_are_refused() {
    fn op(s: &mut Schema) {
        s.add_foreign_key_to("posts", "authors")
            .column("author_id")
            .primary_key(["id", "name"]);
    }
    let db = common::sqlite().await;
    let e = failure(&db, op).await;
    assert!(matches!(e, Error::Configuration(_)), "{e:?}");
}

// ---------------------------------------------------------------------------
// 4. `change_table` removals and `morph`

#[tokio::test]
async fn change_table_removes_checks_and_foreign_keys() {
    fn with(s: &mut Schema) {
        base(s);
        s.add_check("posts", "votes_positive", "votes >= 0");
        s.add_foreign_key("posts", "author_id", "authors", "id");
    }
    fn op(s: &mut Schema) {
        s.change_table("posts", |t| {
            t.remove_check("votes_positive", "votes >= 0");
            t.remove_foreign_key("author_id", "authors", "id");
        });
    }
    for db in dbs("r1_change_table_remove").await {
        round_trip(&db, F(with), F(op)).await;
    }
}

#[tokio::test]
async fn morph_options_and_removal() {
    fn op(s: &mut Schema) {
        s.change_table("posts", |t| {
            t.morph("taggable").null().default("Photo").key(|c| {
                c.string();
            });
        });
    }
    fn remove(s: &mut Schema) {
        s.change_table("posts", |t| {
            t.remove_morph("taggable").null().default("Photo").key(|c| {
                c.string();
            });
        });
    }
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        // Rails' sqlite3 adapter writes `ADD "x" type [DEFAULT ..]` and says nothing of a NULL column.
        let (add, null) = if dialect == Dialect::Sqlite {
            ("ADD", "")
        } else {
            ("ADD COLUMN", " NULL")
        };
        let default = if dialect == Dialect::Sqlite {
            " DEFAULT 'Photo'"
        } else {
            " NULL DEFAULT 'Photo'"
        };
        assert_eq!(
            plan(op, dialect).await,
            [
                format!("ALTER TABLE \"posts\" {add} \"taggable_type\" varchar{default}"),
                format!("ALTER TABLE \"posts\" {add} \"taggable_id\" varchar{null}"),
                "CREATE INDEX \"index_posts_on_taggable\" ON \"posts\" \
                 (\"taggable_type\", \"taggable_id\")"
                    .to_owned(),
            ],
            "{dialect:?}"
        );
    }
    for db in dbs("r1_morph").await {
        round_trip(&db, F(base), F(op)).await;
        let migrations = Migrations::new()
            .add(1, "base", F(base))
            .add(2, "add", F(op))
            .add(3, "remove", F(remove));
        let migrator = Migrator::new(&db, migrations);
        migrator.up_to(1).await.unwrap();
        let before = snapshot(&db).await;
        migrator.up_to(2).await.unwrap();
        let with = snapshot(&db).await;
        assert!(has(&with, "index_posts_on_taggable"), "{with:?}");
        migrator.up().await.unwrap();
        assert_eq!(snapshot(&db).await, before, "{:?}", db.dialect());
        migrator.down(1).await.unwrap();
        assert_eq!(snapshot(&db).await, with, "{:?}", db.dialect());
    }
}

/// The inverse of a conditional operation that did nothing does nothing: down
/// neither creates the index `remove_index(..).if_exists()` did not find nor
/// removes the one `add_index(..).if_not_exists()` found.
#[tokio::test]
async fn skipped_conditional_operations_reverse_to_nothing() {
    fn base(s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
        });
        s.create_table("posts", |t| {
            t.id();
            t.integer("votes");
            t.big_integer("author_id");
            t.index("votes");
            t.foreign_key("author_id", "authors", "id");
        });
    }
    fn op(s: &mut Schema) {
        s.add_index("posts", "votes").if_not_exists();
        s.add_foreign_key("posts", "author_id", "authors", "id")
            .if_not_exists();
        s.remove_index("posts", "author_id").if_exists();
        s.remove_check_if_exists("posts", "votes_positive", "votes >= 0");
        // The one operation that does something.
        s.add_index("posts", ["votes", "author_id"]);
    }
    for db in dbs("r1_undo").await {
        round_trip(&db, F(base), F(op)).await;
    }
}

// ---------------------------------------------------------------------------
// The guide's example (docs/guide/migrations.md §3.6), verbatim.

#[tokio::test]
async fn guide_example_runs() {
    fn books(s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
        });
        s.create_table("publishers", |t| {
            t.id();
        });
        s.create_table("books", |t| {
            t.id();
            t.big_integer("author_id");
            t.integer("pages");
            t.references("publisher_id", "publishers").foreign_key(true);
            t.check("pages_positive", "pages > 0");
        });
    }
    fn guide(s: &mut Schema) {
        s.create_table("events", |t| {
            t.id();
            t.datetime("starts_at").precision(0);
            t.decimal_unbounded("ratio");
            t.morph("subject").null().default("Book").key(|c| {
                c.string();
            });
            t.timestamps().null().precision(3);
        });
        s.add_foreign_key_to("books", "authors")
            .deferrable_immediate()
            .validate(false)
            .if_not_exists();
        s.change_table("books", |t| {
            t.remove_check("pages_positive", "pages > 0");
            t.remove_foreign_key_to("publishers");
        });
    }
    for db in dbs("r1_guide").await {
        round_trip(&db, F(books), F(guide)).await;
    }
}
