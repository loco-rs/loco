//! Pool counters, `flush_pool` and `prepopulate_pool` (unit BE, D1031): Rails
//! `connection_pool_test` `stat` / `flush!` / `prepopulate`, on SQLite and (with `ORM_PG_URL`) Postgres.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use crate::scratch;
use loco_orm::pool_settings::PoolSettings;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db};

async fn connect(url: &str, min: &str, max: &str) -> Db {
    let settings = PoolSettings::from_pairs(&[
        ("min_connections", Some(min)),
        ("max_connections", Some(max)),
    ])
    .unwrap();
    Db::connect_with(settings.apply(ConnectOptions::new(url)))
        .await
        .unwrap()
}

/// A returned connection reaches the idle list on a background task.
async fn settled(db: &Db) {
    for _ in 0..100 {
        if db.pool_status().busy() == 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

async fn cycle(url: &str) {
    let db = connect(url, "0", "4").await;
    let stat = db.pool_status();
    assert_eq!(stat.busy(), 0);

    // A statement opens one connection and hands it back.
    raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(&db)
        .await
        .unwrap();
    settled(&db).await;
    let stat = db.pool_status();
    assert!(stat.size >= 1);
    assert_eq!(stat.busy(), 0);
    assert_eq!(stat.idle, stat.size as usize);

    // flush closes the idle ones and the pool opens another on demand.
    let closed = db.flush_idle(0).await;
    assert!(closed >= 1);
    assert_eq!(db.pool_status().idle, 0);
    raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert!(db.pool_status().size >= 1);
}

async fn fill(url: &str) {
    let db = connect(url, "3", "4").await;
    db.flush_idle(0).await;
    db.prepopulate().await.unwrap();
    settled(&db).await;
    let stat = db.pool_status();
    assert!(
        stat.size >= 3,
        "prepopulate reaches min_connections: {stat:?}"
    );
    assert_eq!(stat.busy(), 0);
}

#[tokio::test]
async fn sqlite_counters_and_flush() {
    // a file database: every `:memory:` connection would be its own database
    let dir = scratch::path(format!("be_pool_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    cycle(&url).await;
    fill(&url).await;
    std::fs::remove_file(dir).ok();
}

#[tokio::test]
async fn postgres_counters_and_flush() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    cycle(&url).await;
    fill(&url).await;
}

#[tokio::test]
async fn postgres_max_age_retires_a_connection() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let settings =
        PoolSettings::from_pairs(&[("max_connections", Some("1")), ("max_age", Some("0.3"))])
            .unwrap();
    let db = Db::connect_with(settings.apply(ConnectOptions::new(&url)))
        .await
        .unwrap();
    let pid = || async {
        raw::query::<(i32,)>("SELECT pg_backend_pid()")
            .one()
            .on(&db)
            .await
            .unwrap()
            .0
    };
    let first = pid().await;
    assert_eq!(
        pid().await,
        first,
        "within max_age the connection is reused"
    );
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    assert_ne!(
        pid().await,
        first,
        "past max_age a new connection is opened"
    );
}

async fn waiting(url: &str) {
    let db = connect(url, "0", "1").await;
    let held = db.acquire().await.unwrap();
    assert_eq!(db.pool_status().waiting, 0);
    let other = db.clone();
    let task = tokio::spawn(async move { other.acquire().await.map(|_| ()) });
    for _ in 0..200 {
        if db.pool_status().waiting == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(db.pool_status().waiting, 1, "one caller is queued");
    drop(held);
    task.await.unwrap().unwrap();
    assert_eq!(db.pool_status().waiting, 0, "the queue drained");
}

async fn flush_keeps(url: &str) {
    let db = connect(url, "0", "4").await;
    let held: Vec<_> = vec![
        db.acquire().await.unwrap(),
        db.acquire().await.unwrap(),
        db.acquire().await.unwrap(),
    ];
    drop(held);
    settled(&db).await;
    assert_eq!(db.pool_status().size, 3);
    assert_eq!(db.flush_idle(1).await, 2, "two closed, one kept");
    // the closed connections leave the pool on a background task
    for _ in 0..100 {
        if db.pool_status().size == 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(db.pool_status().size, 1);
}

#[tokio::test]
async fn sqlite_waiting_and_flush_keep() {
    let dir = scratch::path(format!("be_pool_w_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    waiting(&url).await;
    flush_keeps(&url).await;
    std::fs::remove_file(dir).ok();
}

#[tokio::test]
async fn postgres_waiting_and_flush_keep() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    waiting(&url).await;
    flush_keeps(&url).await;
}

#[tokio::test]
async fn postgres_keepalive_timer_replaces_a_killed_connection() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    // the timer alone, without `test_before_acquire`
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(1)
            .keepalive_interval(Some(std::time::Duration::from_millis(100))),
    )
    .await
    .unwrap();
    let admin = Db::connect(&url).await.unwrap();
    let pid = || async {
        raw::query::<(i32,)>("SELECT pg_backend_pid()")
            .one()
            .on(&db)
            .await
            .unwrap()
            .0
    };
    let first = pid().await;
    settled(&db).await;
    raw::query::<(bool,)>(&format!("SELECT pg_terminate_backend({first})"))
        .one()
        .on(&admin)
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    let second = pid().await;
    assert_ne!(first, second, "the timer dropped the dead connection");
}

#[tokio::test]
async fn sqlite_keepalive_timer_leaves_live_connections() {
    let dir = scratch::path(format!("be_pool_k_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    let db = Db::connect_with(
        ConnectOptions::new(&url)
            .max_connections(2)
            .keepalive_interval(Some(std::time::Duration::from_millis(50))),
    )
    .await
    .unwrap();
    raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(&db)
        .await
        .unwrap();
    settled(&db).await;
    let size = db.pool_status().size;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(db.pool_status().size, size, "live connections stay");
    raw::query::<(i64,)>("SELECT 1")
        .one()
        .on(&db)
        .await
        .unwrap();
    std::fs::remove_file(dir).ok();
}
