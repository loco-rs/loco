//! Opening a SQLite file that another process creates, or switches to WAL, at the same moment.
#![cfg(feature = "sqlite")]

use std::time::{Duration, Instant};

use crate::scratch;
use loco_orm::{raw, ConnectOptions, Db, Error};
use sqlx::{Connection as _, SqliteConnection};

fn file(tag: &str) -> (scratch::Scratch, String) {
    let path = scratch::path(format!("loco-orm-open-{tag}-{}.db", std::process::id()));
    let url = format!("sqlite://{}", path.display());
    (path, url)
}

/// A connection of its own, as another process has it, in a write transaction on a file that is not in
/// WAL mode yet.
async fn writing(url: &str) -> SqliteConnection {
    let mut other = SqliteConnection::connect(&format!("{url}?mode=rwc"))
        .await
        .unwrap();
    for sql in ["CREATE TABLE t (id INTEGER PRIMARY KEY)", "BEGIN IMMEDIATE"] {
        sqlx::query(sql).execute(&mut other).await.unwrap();
    }
    other
}

#[tokio::test]
async fn opening_waits_for_the_file() {
    let (_guard, url) = file("wait");
    let mut other = writing(&url).await;
    let release = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        sqlx::query("COMMIT").execute(&mut other).await.unwrap();
    };
    let (db, ()) = tokio::join!(Db::connect(&url), release);
    let mode: (String,) = raw::query("PRAGMA journal_mode")
        .one()
        .on(&db.unwrap())
        .await
        .unwrap();
    assert_eq!(mode.0, "wal");
}

#[tokio::test]
async fn opening_gives_up_after_the_lock_timeout() {
    let (_guard, url) = file("limit");
    let _other = writing(&url).await;
    let started = Instant::now();
    let options = ConnectOptions::new(&url).lock_timeout(Some(Duration::from_millis(200)));
    let error = Db::connect_with(options).await.map(|_| ()).unwrap_err();
    assert!(matches!(error, Error::StatementTimeout { .. }), "{error:?}");
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(200) && waited < Duration::from_secs(3),
        "{waited:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_file_opened_by_many_at_once() {
    for round in 0..40 {
        let (_guard, url) = file(&format!("many{round}"));
        let opening: Vec<_> = (0..8)
            .map(|_| {
                let url = url.clone();
                tokio::spawn(async move { Db::connect(&url).await.map(|_| ()) })
            })
            .collect();
        for open in opening {
            open.await.unwrap().unwrap();
        }
    }
}

#[tokio::test]
async fn mode_rw_does_not_create_the_file() {
    let (path, url) = file("rw");
    let dir = path.with_extension("dir");
    for target in [url, format!("sqlite://{}/new.db", dir.display())] {
        let error = Db::connect(&format!("{target}?mode=rw"))
            .await
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(error, Error::NoDatabase { .. }), "{error:?}");
    }
    assert!(!path.exists() && !dir.exists());
}

/// The first statements of each opener, reads and writes, right after the simultaneous opens.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_file_used_by_many_at_once() {
    for round in 0..40 {
        let (_guard, url) = file(&format!("use{round}"));
        let start = std::sync::Arc::new(tokio::sync::Barrier::new(8));
        let using: Vec<_> = (0..8)
            .map(|_| {
                let (url, start) = (url.clone(), start.clone());
                tokio::spawn(async move {
                    start.wait().await;
                    let db = Db::connect(&url).await?;
                    for sql in [
                        "CREATE TABLE IF NOT EXISTS t (id INTEGER PRIMARY KEY)",
                        "INSERT INTO t DEFAULT VALUES",
                    ] {
                        raw::execute(sql).run().on(&db).await?;
                    }
                    raw::query::<(i64,)>("SELECT count(*) FROM t")
                        .one()
                        .on(&db)
                        .await
                })
            })
            .collect();
        let mut most = 0;
        for used in using {
            most = most.max(used.await.unwrap().unwrap().0);
        }
        assert_eq!(most, 8, "the last opener sees every row");
    }
}
