//! Migration behaviour that no ported Rails test covers. `SQLite`, and PostgreSQL when `ORM_PG_URL` is set.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[allow(
    clippy::duplicate_mod,
    reason = "each area is mounted alone in the conformance crate"
)]
#[path = "../support.rs"]
mod support;

mod arrays;
mod asked;
mod builders;
mod cached;
mod calls;
mod checked;
mod compat;
mod conditional;
mod data;
mod dotted;
mod dumps;
mod imported;
mod keys;
mod late;
mod ledger;
mod names;
mod nested;
mod order;
mod postgres;
mod prepared;
mod rebuilt;
mod references;
mod removals;
mod renames;
mod runs;
mod small;
mod spelling;
mod stopped;
mod tasks;
mod together;
mod undescribed;
mod undescribed_random;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Applied;
use loco_orm::{raw, Db, Result};

use support::common::F;
use support::{alone, common, run};

/// Apply `change` as migration `version`.
async fn up(db: &Db, version: i64, change: fn(&mut Schema)) -> Result<Vec<Applied>> {
    let one = Migrations::new().add(version, "change", F(change));
    Migrator::new(db, one).up().await
}

/// Revert `change`, which ran as migration `version`.
async fn down(db: &Db, version: i64, change: fn(&mut Schema)) -> Result<Vec<Applied>> {
    let one = Migrations::new().add(version, "change", F(change));
    Migrator::new(db, one).down(1).await
}

/// The first column of the one row `sql` reads.
async fn text(db: &Db, sql: &str) -> Option<String> {
    let row = raw::query::<(Option<String>,)>(sql).one().on(db).await;
    row.unwrap().0
}

async fn number(db: &Db, sql: &str) -> i64 {
    raw::query::<(i64,)>(sql).one().on(db).await.unwrap().0
}
