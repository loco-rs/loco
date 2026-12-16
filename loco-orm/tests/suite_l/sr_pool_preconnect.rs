//! Pool `preconnect` and `max_age` jitter (unit SR, D1651): Rails `connection_pool_test`
//! preconnect / jitter, on SQLite and (with `ORM_PG_URL`) Postgres.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;
use loco_orm::pool_settings::PoolSettings;
use loco_orm::{ConnectOptions, Db};

async fn preconnect(url: &str) {
    let lazy = PoolSettings::from_pairs(&[
        ("min_connections", Some("3")),
        ("max_connections", Some("5")),
    ])
    .unwrap();
    assert!(!lazy.preconnect);
    let db = Db::connect_with(lazy.apply(ConnectOptions::new(url)))
        .await
        .unwrap();
    // sqlx already fills `min_connections` at connect, so the lazy start is not observable
    assert!(db.pool_status().size >= 3, "{:?}", db.pool_status());
    db.close().await;

    let eager = PoolSettings::from_pairs(&[
        ("min_connections", Some("3")),
        ("max_connections", Some("5")),
        ("preconnect", Some("true")),
    ])
    .unwrap();
    assert!(eager.preconnect);
    let db = Db::connect_with(eager.apply(ConnectOptions::new(url)))
        .await
        .unwrap();
    assert!(db.pool_status().size >= 3, "{:?}", db.pool_status());
    db.close().await;
}

#[tokio::test]
async fn sqlite_preconnect() {
    let path = scratch::path(format!("sr_pre_{}.db", std::process::id()));
    preconnect(&format!("sqlite://{}?mode=rwc", path.display())).await;
    std::fs::remove_file(path).ok();
}

#[tokio::test]
async fn postgres_preconnect() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    preconnect(&url).await;
}

#[tokio::test]
async fn jitter_options_connect() {
    // out-of-range and non-finite fractions are clamped, never an error
    for j in [-1.0, 0.0, 0.5, 2.0, f64::NAN] {
        let db = Db::connect_with(
            ConnectOptions::new("sqlite::memory:")
                .max_lifetime(Some(std::time::Duration::from_secs(60)))
                .max_age_jitter(j),
        )
        .await
        .unwrap();
        db.close().await;
    }
}
