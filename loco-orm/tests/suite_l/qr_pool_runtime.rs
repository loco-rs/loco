//! Pool management on `Db` (unit QR, D1050): the `connection_pool_test.rb` rows that were
//! `deferred(pool-config)`. Rails reads and sets `@idle_since` on its own connection objects;
//! the driver's pool keeps idle age itself, so the idle and lifetime rows are driven by the
//! real clock with short limits, and the flush rows by `Db::flush_idle`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
#![allow(non_snake_case)]

#[allow(dead_code)]
#[path = "../w4_support/scratch.rs"]
mod scratch;
use std::time::Duration;

use loco_orm::{raw, ConnectOptions, Db};

struct Fixture {
    path: scratch::Scratch,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let path = scratch::path(format!("loco-orm-qr-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Self { path }
    }
    fn url(&self) -> String {
        format!("sqlite://{}", self.path.display())
    }
    async fn pool(&self, f: impl FnOnce(ConnectOptions) -> ConnectOptions) -> Db {
        Db::connect_with(f(ConnectOptions::new(self.url()).max_connections(5)))
            .await
            .unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
        }
    }
}

/// A dropped connection goes back to the pool on a spawned task; let it run.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(100)).await;
}

/// Wait until `cond` holds, polling for up to five seconds.
async fn eventually(mut cond: impl FnMut() -> bool) -> bool {
    for _ in 0..100 {
        if cond() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    cond()
}

#[tokio::test]
async fn connection_pool__test_idle_timeout_configuration() {
    let fx = Fixture::new("idle");
    let db = fx
        .pool(|o| o.idle_timeout(Some(Duration::from_millis(300))))
        .await;
    drop(db.acquire().await.unwrap());
    assert_eq!(db.pool_status().size, 1);
    assert!(
        eventually(|| db.pool_status().size == 0).await,
        "idle connection outlived idle_timeout: {:?}",
        db.pool_status()
    );
}

#[tokio::test]
async fn connection_pool__test_min_connections_configuration() {
    let fx = Fixture::new("min");
    let db = fx.pool(|o| o.min_connections(1)).await;
    assert_eq!(db.pool_status().size, 1);
    assert_eq!(db.prepopulate().await.unwrap(), 1);
    assert_eq!(db.pool_status().size, 1);
}

#[tokio::test]
async fn connection_pool__test_prepopulate() {
    let fx = Fixture::new("pre");
    let db = fx.pool(|o| o.min_connections(3)).await;
    // Connecting opens the minimum at once.
    assert_eq!(db.pool_status().size, 3);
    assert_eq!(db.prepopulate().await.unwrap(), 3);
    assert_eq!(db.pool_status().idle, 3);
    // A second call opens nothing more.
    assert_eq!(db.prepopulate().await.unwrap(), 3);
}

#[tokio::test]
async fn connection_pool__test_idle_timeout_configuration_with_min_connections() {
    let fx = Fixture::new("idlemin");
    let db = fx
        .pool(|o| {
            o.min_connections(1)
                .idle_timeout(Some(Duration::from_millis(300)))
        })
        .await;
    let (a, b) = (db.acquire().await.unwrap(), db.acquire().await.unwrap());
    drop((a, b));
    assert_eq!(db.pool_status().size, 2);
    assert!(
        eventually(|| db.pool_status().size == 1).await,
        "{:?}",
        db.pool_status()
    );
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(db.pool_status().size, 1, "the minimum stays open");
}

#[tokio::test]
async fn connection_pool__test_disable_flush() {
    let fx = Fixture::new("noflush");
    let db = fx.pool(|o| o.idle_timeout(None)).await;
    drop(db.acquire().await.unwrap());
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(db.pool_status().size, 1);
}

#[tokio::test]
async fn connection_pool__test_flush() {
    let fx = Fixture::new("flush");
    let db = fx.pool(|o| o.idle_timeout(None)).await;
    let idle = db.acquire().await.unwrap();
    let recent = db.acquire().await.unwrap();
    let active = db.acquire().await.unwrap();
    drop((idle, recent));
    settle().await;
    assert_eq!(db.pool_status().size, 3);
    assert_eq!(db.flush_idle(1).await, 1);
    settle().await;
    assert_eq!(db.pool_status().size, 2);
    assert_eq!(db.pool_status().busy(), 1);
    drop(active);
}

#[tokio::test]
async fn connection_pool__test_flush_bang() {
    let fx = Fixture::new("flushbang");
    let db = fx.pool(|o| o.idle_timeout(None)).await;
    let idle = db.acquire().await.unwrap();
    let recent = db.acquire().await.unwrap();
    let active = db.acquire().await.unwrap();
    drop((idle, recent));
    settle().await;
    assert_eq!(db.flush_idle(0).await, 2);
    settle().await;
    assert_eq!(db.pool_status().size, 1);
    assert_eq!(db.pool_status().idle, 0);
    drop(active);
}

#[tokio::test]
async fn connection_pool__test_connection_pool_stat() {
    let fx = Fixture::new("stat");
    let db = fx.pool(|o| o).await;
    assert_eq!((db.pool_status().size, db.pool_status().busy()), (1, 0));
    let a = db.acquire().await.unwrap();
    let b = db.acquire().await.unwrap();
    let s = db.pool_status();
    assert_eq!((s.size, s.idle, s.busy()), (2, 0, 2));
    drop(a);
    settle().await;
    let s = db.pool_status();
    assert_eq!((s.size, s.idle, s.busy()), (2, 1, 1));
    drop(b);
}

/// `max_lifetime` retires a connection: session state (a temp table) does not survive it.
async fn marker(db: &Db) -> bool {
    raw::query::<(i64,)>("SELECT count(*) FROM sqlite_temp_master WHERE name = 'qr_marker'")
        .one(db)
        .await
        .unwrap()
        .0
        == 1
}

#[tokio::test]
async fn connection_pool__test_max_age() {
    let fx = Fixture::new("age");
    let db = fx
        .pool(|o| {
            o.max_connections(1)
                .max_lifetime(Some(Duration::from_millis(300)))
        })
        .await;
    let conn = db.acquire().await.unwrap();
    raw::execute("CREATE TEMP TABLE qr_marker (n INTEGER)")
        .run(&conn)
        .await
        .unwrap();
    drop(conn);
    assert!(marker(&db).await, "the connection is kept inside its age");
    // The pool retires an aged connection lazily, on its own timer: poll rather than guess a
    // sleep, which a loaded machine overruns.
    let mut retired = false;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if !marker(&db).await {
            retired = true;
            break;
        }
    }
    assert!(retired, "the connection outlived max_lifetime");
}

#[tokio::test]
async fn connection_pool__test_explicit_retirement() {
    let fx = Fixture::new("retire");
    let db = fx.pool(|o| o.max_connections(1).max_lifetime(None)).await;
    let conn = db.acquire().await.unwrap();
    raw::execute("CREATE TEMP TABLE qr_marker (n INTEGER)")
        .run(&conn)
        .await
        .unwrap();
    conn.retire().await;
    drop(conn);
    settle().await;
    assert!(
        !marker(&db).await,
        "a retired connection is not handed out again"
    );
}
