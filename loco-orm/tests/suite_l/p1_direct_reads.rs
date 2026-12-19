//! P1: reads on loco-orm's own SQLite connections. A pool read of a file database in WAL mode runs on a read
//! connection of its own (`loco-orm-sqlite-ffi`); these tests pin what must stay the same as on sqlx and what
//! must stay on sqlx. Whether a read took the direct path is seen from the open file descriptors of the
//! database file: a read connection is one more. Linux only (`/proc/self/fd`).
#![cfg(all(feature = "sqlite", target_os = "linux"))]
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use crate::scratch;
use loco_orm::pool_settings::PoolSettings;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Db, JournalMode};

fn file_url(tag: &str) -> (String, scratch::Scratch, std::path::PathBuf) {
    let path = scratch::path(format!("loco-orm-p1-{tag}-{}.db", std::process::id()));
    let buf = path.to_path_buf();
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", buf.display()));
    }
    (format!("sqlite://{}", buf.display()), path, buf)
}

async fn connect(options: ConnectOptions) -> Db {
    Db::connect_with(options).await.unwrap()
}

fn pool_of(url: &str, max: &str) -> ConnectOptions {
    let settings = PoolSettings::from_pairs(&[
        ("min_connections", Some("0")),
        ("max_connections", Some(max)),
    ])
    .unwrap();
    settings.apply(ConnectOptions::new(url))
}

fn one_connection(url: &str) -> ConnectOptions {
    pool_of(url, "1")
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

async fn count(db: &Db) -> i64 {
    raw::query::<(i64,)>("SELECT count(*) FROM p1_items")
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

async fn setup(db: &Db) {
    raw::execute("CREATE TABLE p1_items (id INTEGER PRIMARY KEY, n INTEGER NOT NULL)")
        .run()
        .on(db)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_pool_read_takes_its_own_connection() {
    let (url, _guard, path) = file_url("takes");
    let db = connect(one_connection(&url)).await;
    setup(&db).await;
    let before = open_handles(&path);
    assert_eq!(count(&db).await, 0);
    assert!(
        open_handles(&path) > before,
        "the read should have opened a connection of its own"
    );
}

#[tokio::test]
async fn a_commit_on_the_pool_is_seen_by_the_next_direct_read() {
    let (url, _guard, path) = file_url("wal");
    let db = connect(one_connection(&url)).await;
    setup(&db).await;
    assert_eq!(count(&db).await, 0);
    let opened = open_handles(&path);
    for i in 1..=200i64 {
        raw::execute("INSERT INTO p1_items (n) VALUES (?)")
            .bind(i)
            .run()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(count(&db).await, i, "write {i} not seen by the next read");
    }
    // The reads kept using the one read connection.
    assert_eq!(open_handles(&path), opened);
}

#[tokio::test]
async fn a_transaction_reads_its_own_writes_and_the_pool_does_not_until_commit() {
    let (url, _guard, _path) = file_url("tx");
    let db = connect(pool_of(&url, "2")).await;
    setup(&db).await;
    assert_eq!(count(&db).await, 0);

    let tx = db.begin().await.unwrap();
    raw::execute("INSERT INTO p1_items (n) VALUES (1)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let inside: (i64,) = raw::query("SELECT count(*) FROM p1_items")
        .one()
        .on(&tx)
        .await
        .unwrap();
    assert_eq!(
        inside.0, 1,
        "a read in the transaction must see its own write"
    );
    assert_eq!(
        count(&db).await,
        0,
        "the pool must not see an uncommitted write"
    );
    tx.commit().await.unwrap();
    assert_eq!(count(&db).await, 1);
}

#[tokio::test]
async fn reads_that_need_the_writing_connection_stay_on_sqlx() {
    let (url, _guard, _path) = file_url("rowid");
    let db = connect(one_connection(&url)).await;
    setup(&db).await;
    raw::execute("INSERT INTO p1_items (n) VALUES (7)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let (id,): (i64,) = raw::query("SELECT last_insert_rowid()")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(id, 1);
    let (changed,): (i64,) = raw::query("SELECT changes()").one().on(&db).await.unwrap();
    assert_eq!(changed, 1);
}

#[tokio::test]
async fn memory_non_wal_and_hooked_pools_keep_every_read_on_sqlx() {
    let (url, _guard, path) = file_url("rollback");
    let db = connect(one_connection(&url).journal_mode(JournalMode::Delete)).await;
    setup(&db).await;
    let before = open_handles(&path);
    assert_eq!(count(&db).await, 0);
    assert_eq!(
        open_handles(&path),
        before,
        "a rollback-journal database is read through sqlx"
    );
    drop(db);

    let (url, _guard, path) = file_url("hook");
    let db = connect(one_connection(&url).configure_connection(|| async { Ok(()) })).await;
    setup(&db).await;
    let before = open_handles(&path);
    assert_eq!(count(&db).await, 0);
    assert_eq!(
        open_handles(&path),
        before,
        "a configure_connection hook cannot be mirrored"
    );
    drop(db);

    let mem = Db::connect("sqlite::memory:").await.unwrap();
    setup(&mem).await;
    assert_eq!(count(&mem).await, 0);
}

/// Every shape a read can return, once on the direct path (the pool) and once on sqlx (a transaction).
#[tokio::test]
async fn direct_and_sqlx_rows_decode_alike() {
    let (url, _guard, path) = file_url("parity");
    let db = connect(one_connection(&url)).await;
    raw::execute("CREATE TABLE p1_mixed (id INTEGER PRIMARY KEY, i INTEGER, r REAL, t TEXT, b BLOB, d DATETIME, j JSON)").run().on(&db).await
    .unwrap();
    raw::execute(
        "INSERT INTO p1_mixed (i, r, t, b, d, j) VALUES \
         (1, 0.1, 'plain', x'00ff10', '2024-03-05 06:07:08.123', '{\"a\":1}'), \
         (-9223372036854775808, 1e21, '12abc', x'', '2024-03-05T06:07:08', 'not json'), \
         (9223372036854775807, -0.0, '  7 ', NULL, NULL, NULL), \
         (NULL, 123456789.123456789, '', x'41', '1999-12-31 23:59:59', '[]'), \
         ('42', '3.5', 42, 'text-in-blob', 1700000000, '{}')",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let opened = open_handles(&path);

    macro_rules! same {
        ($t:ty, $sql:expr) => {{
            let direct = raw::query::<$t>($sql).all().on(&db).await;
            let tx = db.begin().await.unwrap();
            let sqlx = raw::query::<$t>($sql).all().on(&tx).await;
            drop(tx);
            assert_eq!(format!("{direct:?}"), format!("{sqlx:?}"), "{}", $sql);
        }};
    }
    same!((i64,), "SELECT i FROM p1_mixed ORDER BY id");
    same!((Option<i64>,), "SELECT i FROM p1_mixed ORDER BY id");
    same!((String,), "SELECT t FROM p1_mixed ORDER BY id");
    same!((Option<String>,), "SELECT i FROM p1_mixed ORDER BY id");
    same!((f64,), "SELECT r FROM p1_mixed ORDER BY id");
    same!((Option<f64>,), "SELECT t FROM p1_mixed ORDER BY id");
    same!((Vec<u8>,), "SELECT b FROM p1_mixed ORDER BY id");
    same!((Option<Vec<u8>>,), "SELECT b FROM p1_mixed ORDER BY id");
    same!((bool,), "SELECT i FROM p1_mixed ORDER BY id");
    same!(
        (i64, f64, String),
        "SELECT i, r, t FROM p1_mixed ORDER BY id"
    );
    same!((String,), "SELECT d FROM p1_mixed ORDER BY id");
    same!((String,), "SELECT j FROM p1_mixed ORDER BY id");
    same!(
        (String,),
        "SELECT cast(r AS TEXT) FROM p1_mixed ORDER BY id"
    );
    same!((i64, i64), "SELECT count(*), sum(i) FROM p1_mixed");
    same!((String,), "SELECT typeof(i) FROM p1_mixed ORDER BY id");
    assert!(
        open_handles(&path) > opened,
        "the pool reads should have been direct"
    );
}

/// A write on the pool takes a write connection of its own; a write in a transaction does not.
#[tokio::test]
async fn autocommit_writes_take_their_own_connection_and_transactions_do_not() {
    let (url, _guard, path) = file_url("wtake");
    let db = connect(pool_of(&url, "2")).await;
    setup(&db).await;
    let before = open_handles(&path);
    let tx = db.begin().await.unwrap();
    for i in 0..5 {
        raw::execute("INSERT INTO p1_items (n) VALUES (?)")
            .bind(i)
            .run()
            .on(&tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    assert_eq!(
        open_handles(&path),
        before,
        "a write in a transaction must stay on its sqlx connection"
    );
    let changed = raw::execute("UPDATE p1_items SET n = n + 1")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(changed, 5);
    assert!(
        open_handles(&path) > before,
        "an autocommit write should have opened a connection of its own"
    );
}

/// Direct writes, direct reads, sqlx reads and transactions interleaved: every commit is seen at once,
/// by every kind of reader, and a rolled-back transaction leaves nothing.
#[tokio::test]
async fn direct_writes_interleave_with_reads_and_transactions() {
    let (url, _guard, _path) = file_url("mix");
    let db = connect(pool_of(&url, "3")).await;
    setup(&db).await;
    let mut expect = 0i64;
    for i in 1..=60i64 {
        match i % 4 {
            0 => {
                let tx = db.begin().await.unwrap();
                raw::execute("INSERT INTO p1_items (n) VALUES (?)")
                    .bind(i)
                    .run()
                    .on(&tx)
                    .await
                    .unwrap();
                assert_eq!(count(&db).await, expect, "uncommitted write seen");
                tx.commit().await.unwrap();
                expect += 1;
            }
            1 => {
                let tx = db.begin().await.unwrap();
                raw::execute("INSERT INTO p1_items (n) VALUES (?)")
                    .bind(i)
                    .run()
                    .on(&tx)
                    .await
                    .unwrap();
                tx.rollback().await.unwrap();
            }
            _ => {
                let (id,): (i64,) = raw::query("INSERT INTO p1_items (n) VALUES (?) RETURNING id")
                    .bind(i)
                    .one()
                    .on(&db)
                    .await
                    .unwrap();
                assert!(id > 0);
                expect += 1;
            }
        }
        assert_eq!(count(&db).await, expect, "step {i}");
    }
    let sum: (i64,) = raw::query("SELECT sum(n) FROM p1_items")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert!(sum.0 > 0);
}

/// A failed direct write changes nothing, reports the same error as sqlx would, and the next write works.
#[tokio::test]
async fn a_failed_direct_write_changes_nothing_and_the_pool_carries_on() {
    let (url, _guard, _path) = file_url("wfail");
    let db = connect(pool_of(&url, "2")).await;
    setup(&db).await;
    raw::execute("INSERT INTO p1_items (id, n) VALUES (1, 1)")
        .run()
        .on(&db)
        .await
        .unwrap();
    let dup = raw::execute("INSERT INTO p1_items (id, n) VALUES (1, 2)")
        .run()
        .on(&db)
        .await;
    assert!(dup.is_err(), "a duplicate key must fail");
    let null = raw::execute("INSERT INTO p1_items (n) VALUES (NULL)")
        .run()
        .on(&db)
        .await;
    assert!(null.is_err(), "a NOT NULL violation must fail");
    assert_eq!(count(&db).await, 1);
    raw::execute("INSERT INTO p1_items (id, n) VALUES (2, 2)")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(count(&db).await, 2);
}

/// A write on the pool while another connection holds the write lock waits for it (on sqlx) instead of failing.
#[tokio::test]
async fn a_direct_write_behind_an_open_transaction_falls_back_and_waits() {
    let (url, _guard, _path) = file_url("busy");
    let db = connect(pool_of(&url, "3")).await;
    setup(&db).await;
    // Warm both paths.
    raw::execute("INSERT INTO p1_items (n) VALUES (0)")
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(count(&db).await, 1);

    let tx = db.begin().await.unwrap();
    raw::execute("INSERT INTO p1_items (n) VALUES (1)")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let other = db.clone();
    let waiting = tokio::spawn(async move {
        raw::execute("INSERT INTO p1_items (n) VALUES (2)")
            .run()
            .on(&other)
            .await
    });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(!waiting.is_finished(), "the write must wait for the lock");
    tx.commit().await.unwrap();
    assert_eq!(waiting.await.unwrap().unwrap(), 1);
    assert_eq!(count(&db).await, 3);
}
