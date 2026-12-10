//! D2010: the `change_table` block's reversible removals, `t.remove_timestamps` and
//! `t.remove_references` / `t.remove_belongs_to` (Rails `Table#remove_timestamps`,
//! `Table#remove_references`). They run, and revert, on SQLite and PostgreSQL.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use common::{dbs, two, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Direction, Migrator};
use loco_orm::{Db, Dialect, Reflect};

fn base(s: &mut Schema) {
    s.create_table("users", |t| {
        t.id();
    });
    s.create_table("posts", |t| {
        t.id();
        t.string("title").null();
        t.references("user_id", "users");
        t.timestamps();
    });
}

fn strip(s: &mut Schema) {
    s.change_table("posts", |t| {
        t.remove_timestamps();
        t.remove_reference("user_id", "users");
    });
}

async fn columns(db: &Db) -> Vec<String> {
    db.schema()
        .columns("posts")
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.name)
        .collect()
}

#[tokio::test]
async fn remove_timestamps_and_references_plan_in_rails_order() {
    let db = common::sqlite().await;
    let plan = Migrator::new(&db, two(F(base), F(strip)))
        .plan(Direction::Up, Dialect::Postgres)
        .unwrap();
    let removals: Vec<&String> = plan.iter().filter(|l| l.contains("DROP")).collect();
    let at = |needle: &str| {
        removals
            .iter()
            .position(|l| l.contains(needle))
            .unwrap_or_else(|| panic!("no `{needle}` in {removals:?}"))
    };
    // `remove_columns :updated_at, :created_at`; the reference goes foreign key,
    // index, column.
    assert!(at("\"updated_at\"") < at("\"created_at\""), "{removals:?}");
    assert!(at("CONSTRAINT") < at("\"user_id\""), "{removals:?}");
}

#[tokio::test]
async fn remove_timestamps_and_references_run_and_revert() {
    for db in dbs("ar_change_table").await {
        let m = Migrator::new(&db, two(F(base), F(strip)));
        m.up_to(1).await.unwrap();
        let before = columns(&db).await;
        assert!(before.contains(&"created_at".to_owned()), "{before:?}");
        assert!(before.contains(&"user_id".to_owned()), "{before:?}");
        m.up().await.unwrap();
        assert_eq!(columns(&db).await, ["id", "title"], "{:?}", db.dialect());
        m.down_to(1).await.unwrap();
        let mut back = columns(&db).await;
        back.sort();
        let mut want = before;
        want.sort();
        assert_eq!(back, want, "{:?}", db.dialect());
    }
}
