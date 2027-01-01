//! Commit, rollback, scope and routing behaviour that no ported Rails test covers. `SQLite`, and
//! PostgreSQL when `ORM_PG_URL` is set.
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

mod blocks;
mod callbacks;
mod carried;
mod connections;
mod entered;
mod fixtures;
mod guarded;
mod handles;
mod held;
mod hooked;
mod in_hand;
mod nested;
mod options;
mod parents;
mod pins;
mod pooler;
mod refused;
mod reported;
mod routed;
mod routes;
mod scopes;
mod single;
mod state;
mod undone;

use loco_orm::{raw, Db, Dialect};

use support::{alone, common, run, statements, targets, File, Log};

async fn count(db: &Db, table: &str) -> i64 {
    let sql = format!("SELECT count(*) FROM {table}");
    raw::query::<(i64,)>(&sql).one().on(db).await.unwrap().0
}

/// Each database, on a pool of one connection, with a table `rows_of (id, title)`.
async fn dbs(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        let id = match db.dialect() {
            Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
            _ => "INTEGER PRIMARY KEY",
        };
        run(&db, &format!("CREATE TABLE rows_of (id {id}, title TEXT)")).await;
        out.push(db);
    }
    out
}
