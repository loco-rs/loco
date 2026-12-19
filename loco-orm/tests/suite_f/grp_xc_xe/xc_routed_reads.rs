//! Deferred audit XC (D1853): a read statement sent with `execute` through a reading-role executor
//! runs (Rails `connected_to(role: :reading) { connection.execute("SELECT 1") }`); a write is
//! `Error::ReadOnly`. SQLite always, PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::{raw, Base, ConnectOptions, Registry, Role, Scope, ShardKey};

async fn run(url: &str, ddl: &[&str]) {
    let setup = Db::connect(url).await.unwrap();
    for s in ddl {
        raw::execute(s).run().on(&setup).await.unwrap();
    }
    setup.close().await;
    let db = Db::connect_with(ConnectOptions::new(url).replica_url(url))
        .await
        .unwrap();
    let base = Base("primary");
    let registry = Registry::new().connect(base, ShardKey::DEFAULT, db);
    let reading = registry
        .route(base, &Scope::new().role(Role::Reading))
        .unwrap();
    for sql in ["SELECT 1", "EXPLAIN SELECT * FROM xc_rr_items"] {
        raw::execute(sql)
            .run()
            .on(&reading)
            .await
            .map_or_else(|e| panic!("{sql}: {e:?}"), |_| ());
    }
    let write = raw::execute("INSERT INTO xc_rr_items (name) VALUES ('x')")
        .run()
        .on(&reading)
        .await;
    assert!(matches!(write, Err(Error::ReadOnly { .. })), "{write:?}");
    let (n,): (i64,) = raw::query("SELECT count(*) FROM xc_rr_items")
        .one()
        .on(&reading)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn sqlite_reading_role_executes_reads() {
    let dir = scratch::path(format!("xc_rr_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}/rr.sqlite3?mode=rwc", dir.display());
    run(
        &url,
        &["CREATE TABLE xc_rr_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"],
    )
    .await;
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn postgres_reading_role_executes_reads() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    run(
        &url,
        &[
            "DROP TABLE IF EXISTS xc_rr_items",
            "CREATE TABLE xc_rr_items (id bigserial PRIMARY KEY, name text NOT NULL)",
        ],
    )
    .await;
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE xc_rr_items")
        .run()
        .on(&db)
        .await
        .unwrap();
}
