//! Schema-qualified enum types (D962, pg-enum-ddl): `create_enum("s.mood", ..)`, a column of
//! that type, rename/add/drop in the schema, reversal, and reflection naming. PostgreSQL only;
//! SQLite keeps the `CHECK` and ignores the type DDL.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::{sqlite, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrations, Migrator};
use loco_orm::{raw, Dialect};

async fn plan(f: fn(&mut Schema), dialect: Dialect) -> Vec<String> {
    let db = sqlite().await;
    Migrator::new(&db, Migrations::new().add(1, "m", F(f)))
        .plan(Direction::Up, dialect)
        .unwrap()
        .into_iter()
        .filter(|l| !l.starts_with("-- "))
        .collect()
}

fn up(s: &mut Schema) {
    s.create_schema("d962");
    s.create_enum("d962.mood", ["sad", "ok"]);
    s.create_table("d962.people", |t| {
        t.id();
        t.enum_native("feel", "d962.mood");
    });
    s.add_enum_value("d962.mood", "happy");
    s.rename_enum_value("d962.mood", "ok", "fine");
    s.rename_enum("d962.mood", "d962.feeling");
}

#[tokio::test]
async fn sql_snapshots() {
    let pg = plan(up, Dialect::Postgres).await;
    assert_eq!(pg[0], r#"CREATE SCHEMA "d962""#);
    // Rails' `create_enum` guards the type with an existence check (a `DO` block).
    assert_eq!(
        pg[1],
        "DO $$\nBEGIN\n    IF NOT EXISTS (\n      SELECT 1\n      FROM pg_type t\n      JOIN pg_namespace n ON t.typnamespace = n.oid\n      WHERE t.typname = 'mood'\n        AND n.nspname = 'd962'\n    ) THEN\n        CREATE TYPE \"d962\".\"mood\" AS ENUM ('sad', 'ok');\n    END IF;\nEND\n$$;"
    );
    assert!(pg[2].contains(r#""feel" "d962"."mood""#), "{}", pg[2]);
    assert_eq!(pg[3], r#"ALTER TYPE "d962"."mood" ADD VALUE 'happy'"#);
    assert_eq!(
        pg[4],
        r#"ALTER TYPE "d962"."mood" RENAME VALUE 'ok' TO 'fine'"#
    );
    assert_eq!(pg[5], r#"ALTER TYPE "d962"."mood" RENAME TO "feeling""#);
    // SQLite: the enum type DDL is nothing; the column keeps its CHECK.
    let lite = plan(
        |s| {
            s.create_enum("mood", ["sad", "ok"]);
            s.add_enum_value("mood", "happy");
            s.rename_enum_value("mood", "ok", "fine");
            s.rename_enum("mood", "feeling");
        },
        Dialect::Sqlite,
    )
    .await;
    assert!(lite.iter().all(|l| !l.contains("TYPE")), "{lite:?}");
}

#[tokio::test]
async fn schema_enum_behaviour() {
    let Some(db) = common::pg("d962_enum_schema").await else {
        return;
    };
    Migrator::new(&db, Migrations::new().add(1, "e", F(up)))
        .up()
        .await
        .unwrap();
    // Added and renamed values are in; the old name is gone.
    for ok in ["sad", "happy"] {
        raw::execute(&format!("INSERT INTO d962.people (feel) VALUES ('{ok}')"))
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    assert!(raw::execute("INSERT INTO d962.people (feel) VALUES ('ok')")
        .run()
        .on(&db)
        .await
        .is_err());
    // The column really is of the schema's type.
    raw::execute("INSERT INTO d962.people (feel) VALUES ('fine')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let bad = raw::execute("INSERT INTO d962.people (feel) VALUES ('angry')")
        .run()
        .on(&db)
        .await;
    assert!(bad.is_err());
    raw::execute("DROP SCHEMA IF EXISTS d962 CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
}
