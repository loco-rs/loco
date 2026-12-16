//! Postgres `create_unlogged_tables_test.rb` rows (D1055), against `ORM_PG_URL`.
#![allow(
    non_snake_case,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

#[path = "../w4_support/common.rs"]
mod common;
#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;

use common::UpOnly;
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{set_create_unlogged_tables, Migrations, Migrator};
use loco_orm::{raw, Db};

static SERIAL: scratch::Serial = scratch::Serial::new("qr_pg_unlogged_SERIAL");

async fn persistence(db: &Db, table: &str) -> String {
    raw::query::<(String,)>("SELECT relpersistence::text FROM pg_class WHERE relname = $1 AND (pg_table_is_visible(oid) OR relpersistence = 't')")
        .bind(table.to_owned())
        .one(db)
        .await
        .unwrap()
        .0
}

async fn run(db: &Db, up: fn(&mut Schema)) {
    Migrator::new(db, Migrations::new().add(1, "m", UpOnly(up)))
        .up()
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_logged_by_default() {
    let _g = SERIAL.lock().await;
    let Some(db) = common::pg("qr_unlogged_a").await else {
        return;
    };
    set_create_unlogged_tables(false);
    run(&db, |s| {
        s.create_table("things", |t| {
            t.id();
        })
    })
    .await;
    assert_eq!(persistence(&db, "things").await, "p");
}

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_unlogged_in_test_environment_when_unlogged_setting_enabled(
) {
    let _g = SERIAL.lock().await;
    let Some(db) = common::pg("qr_unlogged_b").await else {
        return;
    };
    set_create_unlogged_tables(true);
    run(&db, |s| {
        s.create_table("things", |t| {
            t.id();
        })
    })
    .await;
    set_create_unlogged_tables(false);
    assert_eq!(persistence(&db, "things").await, "u");
}

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_not_changed_in_change_table() {
    let _g = SERIAL.lock().await;
    let Some(db) = common::pg("qr_unlogged_c").await else {
        return;
    };
    set_create_unlogged_tables(false);
    run(&db, |s| {
        s.create_table("things", |t| {
            t.id();
        })
    })
    .await;
    set_create_unlogged_tables(true);
    Migrator::new(
        &db,
        Migrations::new().add(
            2,
            "change",
            UpOnly(|s| {
                s.change_table("things", |t| {
                    t.string("name");
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    set_create_unlogged_tables(false);
    assert_eq!(persistence(&db, "things").await, "p");
}

#[tokio::test]
async fn adapters__postgresql__create_unlogged_tables__test_gracefully_handles_temporary_tables() {
    let _g = SERIAL.lock().await;
    let Some(db) = common::pg("qr_unlogged_d").await else {
        return;
    };
    // `temporary` wins over the setting: `CREATE TEMPORARY UNLOGGED TABLE` is a PG error.
    set_create_unlogged_tables(true);
    run(&db, |s| {
        s.create_table("things", |t| {
            t.id();
            t.temporary();
        });
    })
    .await;
    set_create_unlogged_tables(false);
    assert_eq!(persistence(&db, "things").await, "t");
}
