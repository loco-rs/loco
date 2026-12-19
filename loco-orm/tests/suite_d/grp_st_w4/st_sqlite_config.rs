//! SQLite connection config (unit ST, D1004): Rails `sqlite3_adapter_test` /
//! `sqlite3_create_folder_test` behaviours: parent directories are created, pragma overrides
//! apply, a bad pragma errors, `read_only` refuses writes, `Db::database_exists`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::scratch;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Error, JournalMode, Synchronous};

fn tmp(name: &str) -> scratch::Scratch {
    let dir = scratch::path(format!("st_sqlite_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[tokio::test]
async fn creates_missing_parent_directories() {
    let dir = tmp("folder");
    let path = dir.join("a/b/test.sqlite3");
    let url = format!("sqlite://{}", path.display());
    assert!(!Db::database_exists(&url).await.unwrap());
    let db = Db::connect(&url).await.unwrap();
    raw::execute("CREATE TABLE t (id INTEGER PRIMARY KEY)")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert!(path.exists());
    assert!(Db::database_exists(&url).await.unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn pragma_overrides_and_read_only() {
    let dir = tmp("pragma");
    let path = dir.join("p.sqlite3");
    let url = format!("sqlite://{}", path.display());
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .journal_mode(JournalMode::Delete)
            .synchronous(Synchronous::Full)
            .pragma("cache_size", "1234"),
    )
    .await
    .unwrap();
    let (jm,): (String,) = raw::query("PRAGMA journal_mode")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(jm, "delete");
    let (sync,): (i64,) = raw::query("PRAGMA synchronous")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(sync, 2);
    let (cs,): (i64,) = raw::query("PRAGMA cache_size").one().on(&db).await.unwrap();
    assert_eq!(cs, 1234);
    raw::execute("CREATE TABLE t (id INTEGER PRIMARY KEY)")
        .run()
        .on(&db)
        .await
        .unwrap();
    drop(db);

    let ro = Db::connect_with(ConnectOptions::new(&url).read_only(true))
        .await
        .unwrap();
    assert!(raw::query::<(i64,)>("SELECT count(*) FROM t")
        .one()
        .on(&ro)
        .await
        .is_ok());
    assert!(raw::execute("INSERT INTO t DEFAULT VALUES")
        .run()
        .on(&ro)
        .await
        .is_err());
    drop(ro);

    // A missing file is not created read only.
    let missing = format!("sqlite://{}", dir.join("none.sqlite3").display());
    assert!(
        Db::connect_with(ConnectOptions::new(&missing).read_only(true))
            .await
            .is_err()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn invalid_pragma_errors_and_postgres_rejects_read_only() {
    let bad = Db::connect_with(
        ConnectOptions::new("sqlite::memory:").pragma("journal_mode", "wal; DROP TABLE t"),
    )
    .await;
    assert!(bad.is_err());
    if let Ok(url) = crate::common::pg_url() {
        let r = Db::connect_with(ConnectOptions::new(&url).read_only(true)).await;
        assert!(matches!(r, Err(Error::Unsupported { .. })), "{:?}", r.err());
    } else {
        eprintln!("skip postgres: ORM_PG_URL not set");
    }
}
