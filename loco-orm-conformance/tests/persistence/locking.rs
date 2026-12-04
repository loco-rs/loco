//! `locking_test.rb`.
//!
//! Worked examples for row locks and optimistic locking. `person.with_lock { .. }` is a
//! transaction block that first re-reads the row `FOR UPDATE` (`Locked::find`), then
//! writes through the row it got back.
//!
//! Optimistic locking (`lock_version`, `StaleObjectError`) has no loco-orm counterpart,
//! so those rows are `known_gap`s and wait for `#[lock_version]` (GAPS-PP.md).

use loco_orm_conformance::models::People;
use loco_orm_conformance::oracle::Dialect as OracleDialect;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &["people"];

/// Rails' `raise "oops"`: the block's own error next to the ORM's.
#[derive(Debug)]
enum Oops {
    Orm(#[allow(dead_code)] Error),
    Raised,
}

impl From<Error> for Oops {
    fn from(e: Error) -> Self {
        Self::Orm(e)
    }
}

#[tokio::test]
async fn locking__test_with_lock_commits_transaction() {
    // SQLite has no row locks and loco-orm refuses `for_update` there; Rails drops the
    // clause. PostgreSQL runs the port.
    if known_gap(OracleDialect::Sqlite, "sqlite-for-update") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let written = tx
        .transaction(async |sp| {
            // `with_lock` is `lock!` (a `FOR UPDATE` re-read) and the block.
            let person = People::query().for_update().find(Id::new(1), sp).await?;
            person.change().first_name("fooman").update(sp).await
        })
        .await;
    written.unwrap();
    let person = People::find(Id::new(1), &tx).await;
    check("L765", &person.map(|p| p.first_name));
}

#[tokio::test]
async fn locking__test_with_lock_rolls_back_transaction() {
    // SQLite has no row locks and loco-orm refuses `for_update` there; Rails drops the
    // clause. PostgreSQL runs the port.
    if known_gap(OracleDialect::Sqlite, "sqlite-for-update") {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let block: Result<(), Oops> = tx
        .transaction_as(async |sp| {
            let person = People::query().for_update().find(Id::new(1), sp).await?;
            person.change().first_name("fooman").update(sp).await?;
            Err(Oops::Raised)
        })
        .await;
    // `rescue nil`: the error is expected, and what is checked is what was kept.
    let _ = block;
    let person = People::find(Id::new(1), &tx).await;
    check("L776", &person.map(|p| p.first_name));
}

#[tokio::test]
async fn locking__test_lock_existing() {
    // Two copies of one row; the one saved second is stale and must be refused.
    if known_gap(OracleDialect::Sqlite, "optimistic-lock-version")
        || known_gap(OracleDialect::Postgres, "optimistic-lock-version")
    {
        return;
    }
}

#[tokio::test]
async fn locking__test_lock_destroy() {
    // A stale copy cannot delete the row either.
    if known_gap(OracleDialect::Sqlite, "optimistic-lock-version")
        || known_gap(OracleDialect::Postgres, "optimistic-lock-version")
    {
        return;
    }
}
