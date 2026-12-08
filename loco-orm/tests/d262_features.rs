//! Unit D262 (guide §144): write-SQL features. SQL snapshots per dialect (no database
//! needed) and behaviour on SQLite always and Postgres when `ORM_PG_URL` is set.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

#[path = "w4_support/common.rs"]
mod common;

use common::dbs;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Db, Dialect};

#[model(table = "d262_nums")]
pub struct Num {
    pub id: Id<Num>,
    pub name: String,
}

async fn nums(db: &Db) -> Num {
    raw::execute("DROP TABLE IF EXISTS d262_nums").run(db).await.unwrap();
    let ddl = match db.dialect() {
        Dialect::Sqlite => "CREATE TABLE d262_nums (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
        _ => "CREATE TABLE d262_nums (id bigserial PRIMARY KEY, name text NOT NULL)",
    };
    raw::execute(ddl).run(db).await.unwrap();
    let mut last = None;
    for name in ["a", "b", "c"] {
        last = Some(Num::new().name(name).create(db).await.unwrap());
    }
    last.unwrap()
}

// -- 1. `IN` lists past the driver's variable limit (in-list-bind-limit) ------------------

#[tokio::test]
async fn long_in_list_is_written_as_literals() {
    for db in dbs("d262_in_list").await {
        nums(&db).await;
        // Past either driver's limit (SQLite 32766, PostgreSQL 65535 variables).
        let ids = || (1..=70_000_i64).map(Id::<Num>::new);
        assert_eq!(Num::filter(Num::id.in_list(ids())).count(&db).await.unwrap(), 3);
        assert_eq!(Num::filter(Num::id.not_in_list(ids())).count(&db).await.unwrap(), 0);
        // A short list still binds.
        let short = Num::filter(Num::id.in_list(ids().take(2))).to_sql(db.dialect()).unwrap();
        assert!(short.contains("IN (") && !short.contains("IN (1, 2)"), "{short}");
        let long = Num::filter(Num::id.in_list(ids())).to_sql(db.dialect()).unwrap();
        assert!(long.contains("IN (1, 2, 3, 4"), "{}", &long[..120.min(long.len())]);
    }
}
