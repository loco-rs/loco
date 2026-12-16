//! Per-role pool sizes (unit SR, D1653): `replica_max_connections` sizes the replica pool on
//! its own; the primary keeps its settings. SQLite files (the pools are dialect-independent).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;
use loco_orm::{ConnectOptions, Db};

#[tokio::test]
async fn replica_pool_has_its_own_size() {
    let primary_file = scratch::path(format!("sr_rp_p_{}.db", std::process::id()));
    let replica_file = scratch::path(format!("sr_rp_r_{}.db", std::process::id()));
    let p = format!("sqlite://{}?mode=rwc", primary_file.display());
    let r = format!("sqlite://{}?mode=rwc", replica_file.display());
    let db = Db::connect_with(
        ConnectOptions::new(&p)
            .min_connections(3)
            .max_connections(6)
            .replica_url(&r)
            .replica_max_connections(1),
    )
    .await
    .unwrap();
    assert!(db.pool_status().size >= 3, "{:?}", db.pool_status());
    let replica = db.replica_pool_status().unwrap();
    assert_eq!(
        replica.size, 1,
        "min is clamped to the replica's max: {replica:?}"
    );
    db.close().await;
    let no_replica = Db::connect("sqlite::memory:").await.unwrap();
    assert!(no_replica.replica_pool_status().is_none());
}
