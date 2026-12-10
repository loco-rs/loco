//! Rails `adapters/postgresql/active_schema_test.rb`: the exact SQL of `add_index` and
//! `remove_index`, checked on the PostgreSQL plan (no server needed).

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use common::F;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrations, Migrator};
use loco_orm::Dialect;

async fn plan(f: fn(&mut Schema)) -> String {
    let db = common::sqlite().await;
    Migrator::new(&db, Migrations::new().add(1, "m", F(f)))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap()
        .join("\n")
}

fn adds(s: &mut Schema) {
    s.add_index("people", "last_name")
        .unique()
        .where_("state = 'active'");
    s.add_index("people", "last_name")
        .unique()
        .name("index_people_on_lower_last_name")
        .expression("lower(last_name)");
    s.add_index("people", "last_name").concurrently().name("c1");
    s.add_index("people", "last_name")
        .concurrently()
        .if_not_exists()
        .name("c2");
    s.add_index("people", ["last_name", "first_name"])
        .desc("last_name")
        .name("ord");
    for (i, m) in ["gin", "gist", "hash", "btree"].into_iter().enumerate() {
        s.add_index("people", "last_name")
            .using(m)
            .name(&format!("u{i}"));
    }
}

#[tokio::test]
async fn add_index_sql_matches_rails() {
    let sql = plan(adds).await;
    for want in [
        r#"CREATE UNIQUE INDEX "index_people_on_last_name" ON "people" ("last_name") WHERE state = 'active'"#,
        r#"CREATE UNIQUE INDEX "index_people_on_lower_last_name" ON "people" (lower(last_name))"#,
        r#"CREATE INDEX CONCURRENTLY "c1" ON "people" ("last_name")"#,
        r#"CREATE INDEX CONCURRENTLY IF NOT EXISTS "c2" ON "people" ("last_name")"#,
        r#"CREATE INDEX "ord" ON "people" ("last_name" DESC, "first_name")"#,
        r#"CREATE INDEX "u0" ON "people" USING gin ("last_name")"#,
        r#"CREATE INDEX "u3" ON "people" USING btree ("last_name")"#,
    ] {
        assert!(sql.contains(want), "missing {want}\n{sql}");
    }
}

fn removes(s: &mut Schema) {
    s.remove_index("people", "last_name")
        .name("index_people_on_last_name")
        .concurrently();
    s.remove_index("people", "first_name")
        .name("by_first")
        .if_exists();
}

#[tokio::test]
async fn remove_index_sql_matches_rails() {
    let sql = plan_down_safe(removes).await;
    assert!(
        sql.contains(r#"DROP INDEX CONCURRENTLY "index_people_on_last_name""#),
        "{sql}"
    );
    assert!(sql.contains(r#"DROP INDEX IF EXISTS "by_first""#), "{sql}");
}

async fn plan_down_safe(f: fn(&mut Schema)) -> String {
    plan(f).await
}
