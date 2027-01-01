//! A TEMP object (or an ATTACH) lives on one connection, which a read connection of its own cannot see.
//! Once any statement makes one, every read of that pool goes back to sqlx for the pool's lifetime. Other pools
//! keep reading on connections of their own: the switch belongs to the pool, not the process.
#![cfg(all(feature = "sqlite", target_os = "linux"))] // reads `/proc/self/fd`
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use crate::scratch;
use loco_orm::pool_settings::PoolSettings;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db};

#[tokio::test]
async fn a_temp_table_that_shadows_a_real_one_is_what_the_pool_reads() {
    let path = scratch::path(format!("loco-orm-p1-taint-{}.db", std::process::id()));
    let settings = PoolSettings::from_pairs(&[
        ("min_connections", Some("0")),
        ("max_connections", Some("1")),
    ])
    .unwrap();
    let db = Db::connect_with(
        settings.apply(ConnectOptions::new(format!("sqlite://{}", path.display()))),
    )
    .await
    .unwrap();
    raw::execute("CREATE TABLE p1_t (x INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO p1_t VALUES (1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let rows = || {
        raw::query::<(i64,)>("SELECT x FROM p1_t ORDER BY x")
            .all()
            .on(&db)
    };
    assert_eq!(rows().await.unwrap(), vec![(1,)]);

    // The only connection now has a TEMP table of the same name, which shadows the real one.
    raw::execute("CREATE TEMP TABLE p1_t (x INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("INSERT INTO p1_t VALUES (2), (3)")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(rows().await.unwrap(), vec![(2,), (3,)]);
}

/// File descriptors of this process that point at `path` itself (not `-wal` or `-shm`).
fn open_handles(path: &std::path::Path) -> usize {
    let want = std::fs::canonicalize(path).unwrap();
    std::fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|e| std::fs::read_link(e.path()).ok())
        .filter(|target| *target == want)
        .count()
}

async fn one_connection(tag: &str) -> (Db, scratch::Scratch) {
    let path = scratch::path(format!("loco-orm-p1-taint-{tag}-{}.db", std::process::id()));
    let settings = PoolSettings::from_pairs(&[
        ("min_connections", Some("0")),
        ("max_connections", Some("1")),
    ])
    .unwrap();
    let db = Db::connect_with(
        settings.apply(ConnectOptions::new(format!("sqlite://{}", path.display()))),
    )
    .await
    .unwrap();
    raw::execute("CREATE TABLE p1_s (x INTEGER)")
        .run()
        .on(&db)
        .await
        .unwrap();
    (db, path)
}

async fn count(db: &Db) -> i64 {
    raw::query::<(i64,)>("SELECT count(*) FROM p1_s")
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn connection_state_on_one_pool_leaves_another_pools_reads_direct() {
    let (tainted, _a) = one_connection("tainted").await;
    let (clean, b) = one_connection("clean").await;

    // The first pool's only connection gets TEMP state and is asked for `last_insert_rowid()`.
    raw::execute("CREATE TEMP TABLE p1_scratch (x INTEGER)")
        .run()
        .on(&tainted)
        .await
        .unwrap();
    raw::execute("INSERT INTO p1_s VALUES (1)")
        .run()
        .on(&tainted)
        .await
        .unwrap();
    raw::query::<(i64,)>("SELECT last_insert_rowid()")
        .one()
        .on(&tainted)
        .await
        .unwrap();
    assert_eq!(count(&tainted).await, 1);

    // The other pool still reads on a connection of its own.
    let before = open_handles(&b);
    assert_eq!(count(&clean).await, 0);
    assert!(
        open_handles(&b) > before,
        "another pool's read should still have opened a connection of its own"
    );
}
