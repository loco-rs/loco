//! BE (D1037): KPI 15 faults against the telemetry shapes. A chunked `insert_all` aborted midway
//! (a unique violation in a later chunk, a dropped connection, a dropped future), an `upsert_all`
//! cancelled by a statement timeout or `pg_cancel_backend` while it waits on a row lock, and an
//! exhausted pool. Every fault leaves no partial rows, the error is typed, and the pool recovers.
//! SQLite runs the unique-violation case; the rest need `ORM_PG_URL`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::faultproxy;
use crate::scratch;

use std::time::{Duration, Instant};

use chrono::{TimeZone, Utc};
use faultproxy::{Mode, Proxy};
use loco_orm::error::Phase;
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "kt_devices")]
pub struct Device {
    pub id: Id<Device>,
    pub serial: String,
    pub name: String,
}

#[model(table_name = "kt_readings")]
pub struct Reading {
    pub id: Id<Reading>,
    pub device_id: i64,
    pub metric: String,
    pub recorded_at: Timestamp,
    pub payload: Option<Json<serde_json::Value>>,
}

/// More rows than one statement carries binds on either dialect (4 binds a row: 32 766 on
/// SQLite, 65 535 on PostgreSQL), so the insert is several statements.
const ROWS: i64 = 20_000;
const BOUND: Duration = Duration::from_secs(20);

macro_rules! rows {
    ($dup_at:expr) => {{
        let base = Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap();
        let dup_at: Option<i64> = $dup_at;
        (0..ROWS)
            .map(|n| {
                // `dup_at` repeats the first row's key late in the list: a later chunk violates.
                let k = if Some(n) == dup_at { 0 } else { n };
                Reading::new()
                    .set(Reading::device_id, 1)
                    .set(Reading::metric, "temp")
                    .set(Reading::recorded_at, base + chrono::Duration::seconds(k))
                    .set(Reading::payload, Some(Json(serde_json::json!({"seq": n}))))
            })
            .collect::<Vec<_>>()
    }};
}

async fn ddl(db: &Db, pg: bool) {
    let (id, ts, js) = if pg {
        ("bigserial PRIMARY KEY", "timestamptz", "jsonb")
    } else {
        ("INTEGER PRIMARY KEY AUTOINCREMENT", "TEXT", "TEXT")
    };
    for sql in [
        "DROP TABLE IF EXISTS kt_readings".to_owned(),
        "DROP TABLE IF EXISTS kt_devices".to_owned(),
        format!("CREATE TABLE kt_devices (id {id}, serial varchar(40) NOT NULL UNIQUE, name varchar(100) NOT NULL)"),
        format!(
            "CREATE TABLE kt_readings (id {id}, device_id bigint NOT NULL, metric varchar(30) NOT NULL, \
             recorded_at {ts} NOT NULL, payload {js}, UNIQUE (device_id, metric, recorded_at))"
        ),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
}

async fn count(db: &Db, table: &str) -> i64 {
    raw::query::<(i64,)>(&format!("SELECT count(*) FROM {table}"))
        .one()
        .on(db)
        .await
        .unwrap()
        .0
}

/// The Postgres runs share the fixed `kt_*` tables, so they take turns inside this binary.
static PG_TABLES: scratch::Serial = scratch::Serial::new("be_fault_telemetry_PG_TABLES");

async fn pg(options: impl FnOnce(ConnectOptions) -> ConnectOptions) -> Option<Db> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("be_fault_telemetry: ORM_PG_URL is not set; the Postgres runs are skipped");
        return None;
    };
    Some(
        Db::connect_with(options(ConnectOptions::new(url)))
            .await
            .unwrap(),
    )
}

async fn alive(db: &Db) {
    let one = tokio::time::timeout(
        Duration::from_secs(5),
        raw::query::<(i32,)>("SELECT 1").one().on(db),
    )
    .await
    .expect("the pool hung")
    .unwrap();
    assert_eq!(one.0, 1);
}

#[tokio::test]
async fn sqlite_unique_violation_in_a_later_chunk_leaves_no_rows() {
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:").max_connections(1))
        .await
        .unwrap();
    ddl(&db, false).await;
    let err = Reading::insert_all(rows!(Some(ROWS - 1)))
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::UniqueViolation(_)), "{err:?}");
    assert_eq!(err.label(), "unique_violation");
    assert_eq!(count(&db, "kt_readings").await, 0, "partial rows");
    Reading::insert_all(rows!(None))
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(count(&db, "kt_readings").await, ROWS);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pg_unique_violation_in_a_later_chunk_leaves_no_rows() {
    let _serial = PG_TABLES.lock().await;
    let Some(db) = pg(|o| o.max_connections(2)).await else {
        return;
    };
    ddl(&db, true).await;
    let err = Reading::insert_all(rows!(Some(ROWS - 1)))
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::UniqueViolation(_)), "{err:?}");
    assert!(!err.is_retryable());
    assert_eq!(count(&db, "kt_readings").await, 0, "partial rows");
    alive(&db).await;
    Reading::insert_all(rows!(None))
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(count(&db, "kt_readings").await, ROWS);
    raw::execute("DROP TABLE kt_readings")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE kt_devices")
        .run()
        .on(&db)
        .await
        .unwrap();
}

/// The connection is cut after the first chunk has been sent: `ConnectionLost`, nothing stored,
/// and a new run through a healed proxy lands whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pg_connection_cut_mid_insert_many_is_typed_and_leaves_no_rows() {
    let _serial = PG_TABLES.lock().await;
    let Some(direct) = pg(|o| o.max_connections(2)).await else {
        return;
    };
    ddl(&direct, true).await;
    let url = crate::common::pg_url().unwrap();
    let (proxy, via) = Proxy::start(&url).await;
    let through = Db::connect_with(ConnectOptions::new(&via).max_connections(1))
        .await
        .unwrap();
    alive(&through).await;
    // Cut inside the first chunk (200 kB) and inside the second (1.4 MB; a chunk is ~1 MB).
    for after in [200_000usize, 1_400_000] {
        proxy.pass();
        alive(&through).await;
        proxy.mode(Mode::CutAfter(after));
        let started = Instant::now();
        let err = Reading::insert_all(rows!(None))
            .run()
            .on(&through)
            .await
            .unwrap_err();
        assert!(started.elapsed() < BOUND, "hung");
        assert!(
            matches!(err, Error::ConnectionLost { .. }),
            "untyped: {err:?}"
        );
        assert!(
            matches!(
                err,
                Error::ConnectionLost {
                    phase: Phase::InTransaction | Phase::AutocommitWrite
                }
            ),
            "{err:?}"
        );
        assert_eq!(count(&direct, "kt_readings").await, 0, "partial rows");
    }
    proxy.pass();
    alive(&through).await;
    Reading::insert_all(rows!(None))
        .run()
        .on(&through)
        .await
        .unwrap();
    assert_eq!(count(&direct, "kt_readings").await, ROWS);
    raw::execute("DROP TABLE kt_readings")
        .run()
        .on(&direct)
        .await
        .unwrap();
    raw::execute("DROP TABLE kt_devices")
        .run()
        .on(&direct)
        .await
        .unwrap();
}

/// The `insert_all` future dropped at several points: no partial rows, no session idle in a
/// transaction, the pool whole.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pg_dropped_insert_many_future_leaves_no_rows() {
    let _serial = PG_TABLES.lock().await;
    let Some(db) = pg(|o| o.max_connections(1).acquire_timeout(Duration::from_secs(2))).await
    else {
        return;
    };
    ddl(&db, true).await;
    let mut cut = 0;
    for micros in [50u64, 500, 5_000, 20_000] {
        let out = tokio::time::timeout(
            Duration::from_micros(micros),
            Reading::insert_all(rows!(None)).run().on(&db),
        )
        .await;
        if out.is_ok() {
            // Finished before the deadline: clear it for the next round.
            raw::execute("DELETE FROM kt_readings")
                .run()
                .on(&db)
                .await
                .unwrap();
            continue;
        }
        cut += 1;
        alive(&db).await;
        assert_eq!(count(&db, "kt_readings").await, 0, "after {micros}us");
    }
    assert!(cut >= 2, "the deadlines never cut the insert ({cut})");
    let mut idle = -1;
    for _ in 0..40 {
        idle = raw::query::<(i64,)>(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
             AND state LIKE 'idle in transaction%' AND pid <> pg_backend_pid()",
        )
        .one()
        .on(&db)
        .await
        .unwrap()
        .0;
        if idle == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(idle, 0, "session idle in a transaction");
    raw::execute("DROP TABLE kt_readings")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE kt_devices")
        .run()
        .on(&db)
        .await
        .unwrap();
}

macro_rules! devices {
    () => {
        ["M-1", "M-2", "M-3"]
            .iter()
            .map(|s| {
                Device::new()
                    .set(Device::serial, *s)
                    .set(Device::name, "renamed")
            })
            .collect::<Vec<_>>()
    };
}

/// `upsert_all` blocks on a row another transaction holds. A statement timeout cancels it:
/// `StatementTimeout`, none of its rows (new or updated) applied. `pg_cancel_backend` does the
/// same with a typed error.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pg_upsert_many_cancelled_while_blocked_is_typed_and_applies_nothing() {
    let _serial = PG_TABLES.lock().await;
    let Some(db) = pg(|o| {
        o.max_connections(4)
            .statement_timeout(Some(Duration::from_millis(300)))
    })
    .await
    else {
        return;
    };
    ddl(&db, true).await;
    for s in ["M-1", "M-2"] {
        Device::new()
            .set(Device::serial, s)
            .set(Device::name, "orig")
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    // A second connection holds M-2's row.
    let holder = db.begin().await.unwrap();
    raw::execute("SELECT id FROM kt_devices WHERE serial = 'M-2' FOR UPDATE")
        .run()
        .on(&holder)
        .await
        .unwrap();

    let started = Instant::now();
    let err = Device::upsert_all(devices!())
        .on_conflict(Device::serial)
        .update_all_columns()
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(5), "hung");
    assert!(matches!(err, Error::StatementTimeout { .. }), "{err:?}");
    assert!(!err.is_retryable());
    holder.rollback().await.unwrap();
    let names: Vec<(String, String)> =
        raw::query("SELECT serial, name FROM kt_devices ORDER BY serial")
            .all()
            .on(&db)
            .await
            .unwrap();
    assert_eq!(
        names,
        [
            ("M-1".to_owned(), "orig".to_owned()),
            ("M-2".to_owned(), "orig".to_owned())
        ],
        "a cancelled upsert_many left rows"
    );
    alive(&db).await;
    // Unblocked, the same upsert lands whole.
    Device::upsert_all(devices!())
        .on_conflict(Device::serial)
        .update_all_columns()
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(count(&db, "kt_devices").await, 3);
    raw::execute("DROP TABLE kt_readings")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE kt_devices")
        .run()
        .on(&db)
        .await
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pg_upsert_many_cancelled_by_the_server_is_typed() {
    let _serial = PG_TABLES.lock().await;
    let Some(db) = pg(|o| o.max_connections(4)).await else {
        return;
    };
    let admin = pg(|o| o.max_connections(1)).await.unwrap();
    ddl(&db, true).await;
    Device::new()
        .set(Device::serial, "M-2")
        .set(Device::name, "orig")
        .create()
        .on(&db)
        .await
        .unwrap();
    let holder = db.begin().await.unwrap();
    raw::execute("SELECT id FROM kt_devices WHERE serial = 'M-2' FOR UPDATE")
        .run()
        .on(&holder)
        .await
        .unwrap();
    let canceller = {
        let admin = admin.clone();
        tokio::spawn(async move {
            // Wait until the upsert is waiting on the lock, then cancel it.
            for _ in 0..100 {
                let (n,): (i64,) = raw::query(
                    "SELECT count(*) FROM pg_stat_activity WHERE wait_event_type = 'Lock' \
                     AND query LIKE 'INSERT INTO \"kt_devices\"%'",
                )
                .one()
                .on(&admin)
                .await
                .unwrap();
                if n > 0 {
                    raw::query::<(bool,)>(
                        "SELECT pg_cancel_backend(pid) FROM pg_stat_activity \
                         WHERE wait_event_type = 'Lock' AND query LIKE 'INSERT INTO \"kt_devices\"%'",
                    )
                    .all().on(&admin)
                    .await
                    .unwrap();
                    return true;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            false
        })
    };
    let err = Device::upsert_all(devices!())
        .on_conflict(Device::serial)
        .update_all_columns()
        .run()
        .on(&db)
        .await
        .unwrap_err();
    assert!(canceller.await.unwrap(), "the upsert never waited");
    assert!(
        matches!(err, Error::StatementTimeout { .. }),
        "untyped: {err:?}"
    );
    holder.rollback().await.unwrap();
    assert_eq!(count(&db, "kt_devices").await, 1, "partial rows");
    alive(&db).await;
    raw::execute("DROP TABLE kt_readings")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE kt_devices")
        .run()
        .on(&db)
        .await
        .unwrap();
}

/// Every connection held: an `insert_all` waits for the acquire timeout and fails with
/// `PoolTimeout` without having stored a row; once the holders end, it lands.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pg_exhausted_pool_refuses_insert_many_typed_and_stores_nothing() {
    let _serial = PG_TABLES.lock().await;
    let Some(db) = pg(|o| {
        o.max_connections(2)
            .min_connections(0)
            .acquire_timeout(Duration::from_millis(300))
    })
    .await
    else {
        return;
    };
    ddl(&db, true).await;
    let a = db.begin().await.unwrap();
    let b = db.begin().await.unwrap();
    raw::execute("SELECT 1").run().on(&a).await.unwrap();
    raw::execute("SELECT 1").run().on(&b).await.unwrap();
    let started = Instant::now();
    let mut waiters = Vec::new();
    for _ in 0..4 {
        let db = db.clone();
        waiters.push(tokio::spawn(async move {
            Reading::insert_all(rows!(None))
                .run()
                .on(&db)
                .await
                .map(|_| ())
        }));
    }
    for _ in 0..2 {
        let db = db.clone();
        waiters.push(tokio::spawn(async move {
            Device::upsert_all(devices!())
                .on_conflict(Device::serial)
                .update_all_columns()
                .run()
                .on(&db)
                .await
                .map(|_| ())
        }));
    }
    for w in waiters {
        let err = w.await.unwrap().unwrap_err();
        assert!(matches!(err, Error::PoolTimeout { .. }), "{err:?}");
        assert!(err.is_retryable());
    }
    assert!(started.elapsed() < Duration::from_secs(5), "hung");
    a.rollback().await.unwrap();
    b.rollback().await.unwrap();
    assert_eq!(count(&db, "kt_readings").await, 0);
    assert_eq!(count(&db, "kt_devices").await, 0);
    Reading::insert_all(rows!(None))
        .run()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(count(&db, "kt_readings").await, ROWS);
    raw::execute("DROP TABLE kt_readings")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("DROP TABLE kt_devices")
        .run()
        .on(&db)
        .await
        .unwrap();
}
