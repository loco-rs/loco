//! How a column is spelled in each database.
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::ColumnBuilder;
use loco_orm::Dialect;

use super::common::{dbs, pg, sqlite, F};
use super::*;

type Column = fn(&mut ColumnBuilder);

/// What follows the name of a column made by `column`, on PostgreSQL and on SQLite. An error is its message.
async fn spelled(column: Column) -> [String; 2] {
    COLUMN.set(column);
    let db = sqlite().await;
    [Dialect::Postgres, Dialect::Sqlite].map(|dialect| {
        let one = Migrations::new().add(
            1,
            "one",
            F(|s| s.create_table("t", |t| COLUMN.get()(t.string("c").null()))),
        );
        match Migrator::new(&db, one).plan(Direction::Up, dialect) {
            Ok(lines) => {
                let (_, after) = lines[1].split_once("\"c\" ").unwrap();
                let after = after.trim_end();
                after
                    .strip_suffix(')')
                    .unwrap_or(after)
                    .trim_end()
                    .to_owned()
            }
            Err(e) => e.to_string(),
        }
    })
}

thread_local!(static COLUMN: std::cell::Cell<Column> = const { std::cell::Cell::new(|_| ()) });

/// `real` holds four bytes; a list of `f32` is a list of those. SQLite has no `jsonb` and no bits.
#[tokio::test]
async fn a_type_has_its_name_in_each_database() {
    let cases: [(Column, [&str; 2]); 4] = [
        (|c| _ = c.real(), ["real", "real"]),
        (|c| _ = c.jsonb(), ["jsonb", "json"]),
        (
            |c| _ = c.array(|e| _ = e.float()),
            ["real[]", "array columns is not supported on Sqlite"],
        ),
        (
            |c| _ = c.array(|e| _ = e.double()),
            [
                "double precision[]",
                "array columns is not supported on Sqlite",
            ],
        ),
    ];
    for (column, wanted) in cases {
        assert_eq!(spelled(column).await, wanted);
    }
}

/// A number given as SQL is written as it is, any other SQL in parentheses; a whole number is a decimal one in a decimal column.
#[tokio::test]
async fn a_default_is_written_as_rails_writes_it() {
    let cases: [(Column, &str); 7] = [
        (|c| _ = c.integer().default_sql("12"), "integer DEFAULT 12"),
        (
            |c| _ = c.double().default_sql("-1.5"),
            "double precision DEFAULT -1.5",
        ),
        (
            |c| _ = c.integer().default_sql("1 + 1"),
            "integer DEFAULT (1 + 1)",
        ),
        (
            |c| _ = c.string().default_sql("inf"),
            "varchar DEFAULT (inf)",
        ),
        (
            |c| _ = c.double().default(5),
            "double precision DEFAULT 5.0",
        ),
        (
            |c| _ = c.double().default(-5),
            "double precision DEFAULT -5.0",
        ),
        (|c| _ = c.integer().default(5), "integer DEFAULT 5"),
    ];
    for (column, wanted) in cases {
        assert_eq!(spelled(column).await[0], wanted);
    }
}

/// One string given as SQL is a default like any other on SQLite, so that a dump that reads it as one says the same.
#[tokio::test]
async fn a_string_given_as_sql_has_no_parentheses_on_sqlite() {
    let cases: [(Column, &str); 4] = [
        (
            |c| _ = c.string().default_sql("'it''s'"),
            "varchar DEFAULT 'it''s'",
        ),
        (
            |c| _ = c.date().default_sql("'2024-02-29'"),
            "date DEFAULT '2024-02-29'",
        ),
        (
            |c| _ = c.string().default_sql("'a' || 'b'"),
            "varchar DEFAULT ('a' || 'b')",
        ),
        (|c| _ = c.string().default_sql("'"), "varchar DEFAULT (')"),
    ];
    for (column, wanted) in cases {
        assert_eq!(spelled(column).await[1], wanted);
    }
}

/// `text` and `bytea` have no limit on PostgreSQL, but one of 1 GB is a mistake there.
#[tokio::test]
async fn a_limit_past_what_postgresql_holds_is_refused() {
    let cases: [(Column, &str, &str); 4] = [
        (|c| _ = c.text().limit(0x3fff_ffff), "text", "text"),
        (|c| _ = c.binary().limit(0x3fff_ffff), "bytea", "blob"),
        (
            |c| _ = c.text().limit(0x4000_0000),
            "No text type has byte size 1073741824",
            "text",
        ),
        (
            |c| _ = c.binary().limit(0x4000_0000),
            "No binary type has byte size 1073741824",
            "blob",
        ),
    ];
    for (column, postgres, sqlite) in cases {
        let [pg, lite] = spelled(column).await;
        assert!(pg.contains(postgres), "{pg}");
        assert!(lite.starts_with(sqlite), "{lite}");
    }
}

/// A key of two bytes is counted by a sequence of two bytes.
#[tokio::test]
async fn a_key_is_counted_in_its_own_width() {
    let cases: [(Column, &str); 3] = [
        (|c| _ = c.small_integer(), "smallserial"),
        (|c| _ = c.integer(), "serial"),
        (|c| _ = c.bigint(), "bigserial"),
    ];
    for (key, wanted) in cases {
        COLUMN.set(key);
        let db = sqlite().await;
        let one = Migrations::new().add(
            1,
            "one",
            F(|s| s.create_table("t", |t| COLUMN.get()(t.id()))),
        );
        let plan = Migrator::new(&db, one)
            .plan(Direction::Up, Dialect::Postgres)
            .unwrap();
        assert!(
            plan[1].contains(&format!("\"id\" {wanted} PRIMARY KEY")),
            "{plan:?}"
        );
    }
}

/// The default of an enum column is one of its values, in both databases.
#[tokio::test]
async fn an_enum_column_has_a_default() {
    for db in dbs("own_mg_enum_default").await {
        up(&db, 1, |s| {
            s.create_enum("mood", ["glad", "it's odd"]);
            s.create_table("t", |t| {
                t.integer("n");
                t.enum_native("m", "mood").default("it's odd");
            });
        })
        .await
        .unwrap();
        run(&db, "INSERT INTO t (n) VALUES (1)").await;
        let m = text(&db, "SELECT CAST(m AS text) FROM t").await;
        assert_eq!(m.as_deref(), Some("it's odd"));
    }
}

/// An order for all the columns of an index is PostgreSQL's; SQLite leaves it out.
#[tokio::test]
async fn an_order_for_a_whole_index_is_postgresqls() {
    let db = sqlite().await;
    for (dialect, wanted) in [
        (
            Dialect::Postgres,
            r#"("a" DESC NULLS LAST, "b" DESC NULLS LAST)"#,
        ),
        (Dialect::Sqlite, r#"("a", "b")"#),
    ] {
        let one = Migrations::new().add(
            1,
            "one",
            F(|s| _ = s.add_index("t", ["a", "b"]).order_all("DESC NULLS LAST")),
        );
        let plan = Migrator::new(&db, one)
            .plan(Direction::Up, dialect)
            .unwrap();
        assert!(plan[1].ends_with(wanted), "{plan:?}");
    }
}

/// `cast_as` turns text into numbers; without it PostgreSQL refuses to.
#[tokio::test]
async fn a_column_is_cast_to_its_new_type() {
    let Some(db) = pg("own_mg_cast_as").await else {
        return;
    };
    run(&db, "CREATE TABLE t (n varchar)").await;
    run(&db, "INSERT INTO t VALUES ('12')").await;
    up(&db, 1, |s| {
        _ = s.change_column("t", "n", |c| _ = c.integer())
    })
    .await
    .unwrap_err();
    up(&db, 1, |s| {
        _ = s.change_column("t", "n", |c| _ = c.integer()).cast_as()
    })
    .await
    .unwrap();
    assert_eq!(number(&db, "SELECT n::bigint + 1 FROM t").await, 13);
}

/// A quote in the middle of a name is part of it, also next to a quoted schema.
#[tokio::test]
async fn a_name_may_hold_a_quote() {
    let Some(db) = pg("own_mg_quote").await else {
        return;
    };
    up(&db, 1, |s| {
        s.create_table("\"own_mg_quote\".hel\"lo", |t| {
            t.string("title");
        });
    })
    .await
    .unwrap();
    run(&db, r#"INSERT INTO "hel""lo" VALUES ('a')"#).await;
}

/// A name with a NUL in quotes is refused before it reaches the database.
#[tokio::test]
async fn a_name_with_a_nul_is_refused() {
    for name in ["a\0b", "\"a\0b\"", "s.\"a\0b\""] {
        NAME.set(name);
        let one = Migrations::new().add(
            1,
            "one",
            F(|s| {
                s.create_table(NAME.get(), |t| {
                    t.string("title");
                });
            }),
        );
        let refused = one.recorded(1, Direction::Up).unwrap_err().to_string();
        assert!(refused.contains("contains a NUL"), "{refused}");
    }
}

thread_local!(static NAME: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") });
