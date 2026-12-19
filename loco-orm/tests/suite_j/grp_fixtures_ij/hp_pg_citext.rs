//! Rails `adapters/postgresql/citext_test.rb` (bucket pg-citext, D1168). The `citext`
//! extension is database-wide, so the tests take a lock and drop it again (the schema-dump
//! tests expect no extensions).
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]

use super::scratch;
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::pg::Citext;
use loco_orm::prelude::*;
use loco_orm::raw;

use super::common;
use common::UpOnly;

#[model(table_name = "citexts")]
pub struct CitextRow {
    pub id: Id<CitextRow>,
    pub cival: Option<Citext>,
}

static LOCK: scratch::Serial = scratch::Serial::new("hp_pg_citext_LOCK");

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    // reinstall into this test's schema: an earlier install in `public` is off its search_path
    raw::execute("DROP EXTENSION IF EXISTS citext CASCADE")
        .run()
        .on(&db)
        .await
        .unwrap();
    if raw::execute("CREATE EXTENSION citext")
        .run()
        .on(&db)
        .await
        .is_err()
    {
        eprintln!("hp_pg_citext: citext extension unavailable; skipped");
        return None;
    }
    Migrator::new(
        &db,
        Migrations::new().add(
            1,
            "m",
            UpOnly(|s| {
                s.create_table("citexts", |t| {
                    t.id();
                    t.citext("cival").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    Some(db)
}

async fn teardown(db: &Db) {
    raw::execute("DROP TABLE IF EXISTS citexts")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute("DROP EXTENSION IF EXISTS citext")
        .run()
        .on(db)
        .await
        .unwrap();
}

#[tokio::test]
async fn adapters__postgresql__citext__test_citext_enabled() {
    let _g = LOCK.lock().await;
    let Some(db) = setup("hp_citext_enabled").await else {
        return;
    };
    assert!(db.schema().extension_enabled("citext").await.unwrap());
    teardown(&db).await;
}

#[tokio::test]
async fn adapters__postgresql__citext__test_column() {
    let _g = LOCK.lock().await;
    let Some(db) = setup("hp_citext_col").await else {
        return;
    };
    let cols = db.schema().columns("citexts").await.unwrap();
    let c = cols.iter().find(|c| c.name == "cival").unwrap();
    assert_eq!(c.sql_type, "citext");
    assert!(!c.array);
    teardown(&db).await;
}

#[tokio::test]
async fn adapters__postgresql__citext__test_change_table_supports_json() {
    let _g = LOCK.lock().await;
    let Some(db) = setup("hp_citext_change").await else {
        return;
    };
    Migrator::new(
        &db,
        Migrations::new().add(
            2,
            "m2",
            UpOnly(|s| {
                s.change_table("citexts", |t| {
                    t.citext("username").null();
                });
            }),
        ),
    )
    .up()
    .await
    .unwrap();
    let cols = db.schema().columns("citexts").await.unwrap();
    let c = cols.iter().find(|c| c.name == "username").unwrap();
    assert_eq!(c.sql_type, "citext");
    teardown(&db).await;
}

#[tokio::test]
async fn adapters__postgresql__citext__test_write() {
    let _g = LOCK.lock().await;
    let Some(db) = setup("hp_citext_write").await else {
        return;
    };
    CitextRow::new()
        .set(CitextRow::cival, Citext::new("Some CI Text"))
        .create()
        .on(&db)
        .await
        .unwrap();
    let x = CitextRow::query().first().on(&db).await.unwrap().unwrap();
    assert_eq!(x.cival.as_ref().unwrap().0, "Some CI Text");
    let x = x
        .change()
        .set(CitextRow::cival, Citext::new("Some NEW CI Text"))
        .update()
        .on(&db)
        .await
        .unwrap();
    let x = CitextRow::find(x.id).on(&db).await.unwrap();
    assert_eq!(x.cival.unwrap().0, "Some NEW CI Text");
    teardown(&db).await;
}

#[tokio::test]
async fn adapters__postgresql__citext__test_select_case_insensitive() {
    let _g = LOCK.lock().await;
    let Some(db) = setup("hp_citext_select").await else {
        return;
    };
    raw::execute("INSERT INTO citexts (cival) VALUES ('Cased Text')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let x = CitextRow::query()
        .filter(CitextRow::cival.eq(Citext::new("cased text")))
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(x.cival.unwrap().0, "Cased Text");
    teardown(&db).await;
}

#[test]
fn adapters__postgresql__citext__test_case_insensitiveness() {
    // Rails: a citext comparison is not wrapped in LOWER(). Here `eq` renders a plain `=`.
    let sql = CitextRow::query()
        .filter(CitextRow::cival.eq(Citext::new("x")))
        .to_sql(loco_orm::Dialect::Postgres)
        .unwrap();
    assert!(!sql.to_lowercase().contains("lower("), "{sql}");
}
