//! Rails `PostgresqlConnectionTest` session-variable and advisory-lock rows, and
//! `PostgresqlDeferredConstraintsTest` (buckets pg-session-variables, advisory-lock,
//! pg-deferred-constraints). The features are BK's (D889); locks are QR's (D1062).
#![allow(non_snake_case)]
use super::common;

use loco_orm::constraints::{set_constraints, ConstraintMode};
use loco_orm::migrate::{Migrations, Migrator};
use loco_orm::prelude::*;
use loco_orm::sql::{select, val};
use loco_orm::{pg, raw, ConnectOptions, Db, Error, SessionValue};

fn url() -> Option<String> {
    crate::common::pg_url().ok()
}

async fn show(db: &Db, name: &str) -> String {
    raw::query::<(String,)>(&format!("SHOW {name}"))
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

async fn with(name: &str, v: SessionValue) -> Option<Db> {
    Some(
        Db::connect_with(ConnectOptions::new(url()?).session_variable(name, v))
            .await
            .unwrap(),
    )
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_variable_true() {
    let Some(db) = with("debug_print_plan", SessionValue::On).await else {
        return;
    };
    assert_eq!(show(&db, "DEBUG_PRINT_PLAN").await, "on");
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_variable_false() {
    let Some(db) = with("debug_print_plan", SessionValue::Off).await else {
        return;
    };
    assert_eq!(show(&db, "DEBUG_PRINT_PLAN").await, "off");
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_variable_nil() {
    let Some(db) = with("debug_print_plan", SessionValue::Unset).await else {
        return;
    };
    assert_eq!(show(&db, "DEBUG_PRINT_PLAN").await, "off");
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_variable_default() {
    let Some(db) = with("debug_print_plan", SessionValue::Default).await else {
        return;
    };
    assert_eq!(show(&db, "DEBUG_PRINT_PLAN").await, "off");
}

#[tokio::test]
async fn adapters__postgresql__connection__test_set_session_timezone() {
    let Some(db) = with("timezone", SessionValue::text("America/New_York")).await else {
        return;
    };
    assert_eq!(show(&db, "TIME ZONE").await, "America/New_York");
}

const KEY: i64 = 5_295_901_941_911_233_559;

async fn lock(conn: &loco_orm::Connection) -> bool {
    let (b,) = select((pg::try_advisory_lock(val(KEY)),))
        .one()
        .on(conn)
        .await
        .unwrap();
    b
}

async fn unlock(conn: &loco_orm::Connection) -> bool {
    let (b,) = select((pg::advisory_unlock(val(KEY)),))
        .one()
        .on(conn)
        .await
        .unwrap();
    b
}

#[tokio::test]
async fn adapters__postgresql__connection__test_get_and_release_advisory_lock() {
    let Some(url) = url() else { return };
    let db = Db::connect(&url).await.unwrap();
    let conn = db.acquire().await.unwrap();
    assert!(lock(&conn).await);
    let (n,) = raw::query::<(i64,)>(
        "SELECT count(*) FROM pg_locks WHERE locktype = 'advisory' AND pid = pg_backend_pid() AND granted",
    )
    .one().on(&conn)
    .await
    .unwrap();
    assert!(n >= 1);
    let other = db.acquire().await.unwrap();
    assert!(!lock(&other).await);
    assert!(unlock(&conn).await);
}

#[tokio::test]
async fn adapters__postgresql__connection__test_release_non_existent_advisory_lock() {
    let Some(url) = url() else { return };
    let db = Db::connect(&url).await.unwrap();
    let conn = db.acquire().await.unwrap();
    assert!(!unlock(&conn).await);
}

// ---- deferred constraints ------------------------------------------------------------

#[allow(
    clippy::struct_field_names,
    reason = "the column name is part of the table under test"
)]
#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub author_address_id: Option<i64>,
}

async fn setup(name: &str) -> Option<Db> {
    let db = common::pg(name).await?;
    for sql in [
        "CREATE TABLE author_addresses (id bigint PRIMARY KEY)",
        "CREATE TABLE authors (id bigserial PRIMARY KEY, name text NOT NULL, \
         author_address_id bigint CONSTRAINT authors_fk REFERENCES author_addresses(id) DEFERRABLE INITIALLY IMMEDIATE)",
        "CREATE TABLE lessons_students (id bigint PRIMARY KEY, \
         a bigint CONSTRAINT lessons_students_fk REFERENCES author_addresses(id) DEFERRABLE INITIALLY IMMEDIATE)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    let _ = Migrator::new(&db, Migrations::new());
    Some(db)
}

async fn create_author(tx: &loco_orm::Transaction<'_>) -> Result<()> {
    Author::new()
        .set(Author::name, "John Doe".to_owned())
        .set(Author::author_address_id, -1)
        .create()
        .on(tx)
        .await
        .map(|_| ())
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints() {
    let Some(db) = setup("qr_dc1").await else {
        return;
    };
    let r = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &[]).await?;
            create_author(tx).await?;
            set_constraints(tx, ConstraintMode::Immediate, &[]).await?;
            Ok(())
        })
        .await;
    assert!(matches!(r, Err(Error::ForeignKeyViolation(_))), "{r:?}");
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints_with_specific_fk() {
    let Some(db) = setup("qr_dc2").await else {
        return;
    };
    let r = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &["authors_fk"]).await?;
            create_author(tx).await?;
            set_constraints(tx, ConstraintMode::Immediate, &["authors_fk"]).await?;
            Ok(())
        })
        .await;
    assert!(matches!(r, Err(Error::ForeignKeyViolation(_))), "{r:?}");
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints_with_multiple_fks() {
    let Some(db) = setup("qr_dc3").await else {
        return;
    };
    let names = ["lessons_students_fk", "authors_fk"];
    let r = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &names).await?;
            create_author(tx).await?;
            set_constraints(tx, ConstraintMode::Immediate, &names).await?;
            Ok(())
        })
        .await;
    assert!(matches!(r, Err(Error::ForeignKeyViolation(_))), "{r:?}");
}

#[tokio::test]
async fn adapters__postgresql__deferred_constraints__test_defer_constraints_only_defers_single_fk()
{
    let Some(db) = setup("qr_dc4").await else {
        return;
    };
    let r = db
        .transaction(async |tx| {
            set_constraints(tx, ConstraintMode::Deferred, &["lessons_students_fk"]).await?;
            create_author(tx).await
        })
        .await;
    assert!(matches!(r, Err(Error::ForeignKeyViolation(_))), "{r:?}");
}

/// Rails raises `ArgumentError` for `set_constraints(:invalid)`; `ConstraintMode` has only
/// `Deferred` and `Immediate`, so an invalid value cannot be written. The generated SQL is
/// checked for both.
#[test]
fn adapters__postgresql__deferred_constraints__test_set_constraints_requires_valid_value() {
    use loco_orm::constraints::set_constraints_sql;
    assert!(set_constraints_sql(ConstraintMode::Deferred, &[]).ends_with("DEFERRED"));
    assert!(set_constraints_sql(ConstraintMode::Immediate, &[]).ends_with("IMMEDIATE"));
}
