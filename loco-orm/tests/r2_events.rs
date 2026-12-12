//! R2: `Event::OperationFinished` reports how many statements each operation sent
//! and how long they took, on SQLite and (with `ORM_PG_URL`) Postgres. Bookkeeping
//! of `schema_migrations` is not counted.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[path = "w4_support/common.rs"]
mod common;

use std::sync::{Arc, Mutex};

use common::{dbs, two, F};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Event, Migrator};

fn parents(s: &mut Schema) {
    s.create_table("testing_parents", |t| {
        t.id();
    });
}

type Counts = Vec<(i64, u32, u32)>;

/// `(version, index, statements)` of every finished operation going up, then of
/// migration 2 going down.
async fn counts(db: &loco_orm::Db, op: fn(&mut Schema)) -> (Counts, Counts) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let m = Migrator::new(db, two(F(parents), F(op))).on_event(move |e| {
        if let Event::OperationFinished {
            version,
            index,
            statements,
            ..
        } = e
        {
            log.lock().unwrap().push((*version, *index, *statements));
        }
    });
    m.up().await.unwrap();
    let up = std::mem::take(&mut *seen.lock().unwrap());
    m.down(1).await.unwrap();
    let down = std::mem::take(&mut *seen.lock().unwrap());
    (up, down)
}

fn without_index(s: &mut Schema) {
    s.create_table("testings", |t| {
        t.id();
        t.references("testing_parent_id", "testing_parents")
            .null()
            .index(false);
    });
}

fn with_index(s: &mut Schema) {
    s.create_table("testings", |t| {
        t.id();
        t.references("testing_parent_id", "testing_parents").null();
    });
}

fn two_ops(s: &mut Schema) {
    s.add_column("testing_parents", "name", |c| {
        c.string().null();
    });
    s.add_index("testing_parents", "name");
}

#[tokio::test]
async fn a_foreign_key_without_an_index_is_one_statement() {
    for db in dbs("r2_events_one").await {
        // The foreign key goes inside CREATE TABLE on both dialects.
        let (up, down) = counts(&db, without_index).await;
        assert_eq!(up, [(1, 0, 1), (2, 0, 1)]);
        assert_eq!(down, [(2, 0, 1)]);
    }
}

#[tokio::test]
async fn the_index_is_a_second_statement() {
    for db in dbs("r2_events_index").await {
        let (up, _) = counts(&db, with_index).await;
        assert_eq!(up, [(1, 0, 1), (2, 0, 2)]);
    }
}

#[tokio::test]
async fn each_operation_reports_its_own_count_both_ways() {
    for db in dbs("r2_events_ops").await {
        let (up, down) = counts(&db, two_ops).await;
        assert_eq!(up[1..], [(2, 0, 1), (2, 1, 1)]);
        // Going down: remove_index, then remove_column (a table rebuild on SQLite).
        assert_eq!(down.len(), 2, "{down:?}");
        assert_eq!(down[0], (2, 0, 1));
        assert!(down[1].2 >= 1, "{down:?}");
    }
}
