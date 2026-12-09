//! Pool counters, `flush_pool` and `prepopulate_pool` (unit BE, D1031): Rails
//! `connection_pool_test` `stat` / `flush!` / `prepopulate`, on SQLite and (with `ORM_PG_URL`) Postgres.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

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
        if db.pool_status().busy == 0 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
}

async fn cycle(url: &str) {
    let db = connect(url, "0", "4").await;
    let stat = db.pool_status();
    assert_eq!((stat.min, stat.max, stat.busy), (0, 4, 0));

    // A statement opens one connection and hands it back.
    raw::query::<(i64,)>("SELECT 1").one(&db).await.unwrap();
    settled(&db).await;
    let stat = db.pool_status();
    assert!(stat.size >= 1);
    assert_eq!(stat.busy, 0);
    assert_eq!(stat.idle, stat.size as usize);

    // flush closes the idle ones and the pool opens another on demand.
    let closed = db.flush_pool().await;
    assert!(closed >= 1);
    assert_eq!(db.pool_status().idle, 0);
    raw::query::<(i64,)>("SELECT 1").one(&db).await.unwrap();
    assert!(db.pool_status().size >= 1);
}

async fn fill(url: &str) {
    let db = connect(url, "3", "4").await;
    db.flush_pool().await;
    db.prepopulate_pool().await.unwrap();
    settled(&db).await;
    let stat = db.pool_status();
    assert!(
        stat.size >= 3,
        "prepopulate reaches min_connections: {stat:?}"
    );
    assert_eq!(stat.busy, 0);
}

#[tokio::test]
async fn sqlite_counters_and_flush() {
    // a file database: every `:memory:` connection would be its own database
    let dir = std::env::temp_dir().join(format!("be_pool_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", dir.display());
    cycle(&url).await;
    fill(&url).await;
    std::fs::remove_file(dir).ok();
}

#[tokio::test]
async fn postgres_counters_and_flush() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    cycle(&url).await;
    fill(&url).await;
}

#[tokio::test]
async fn postgres_max_age_retires_a_connection() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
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
            .one(&db)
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
