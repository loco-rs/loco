//! KPI 15 fault injection on the clinic schedule: a connection killed mid-transaction, a
//! commit that fails, a pool that times out. After each fault the three invariants of
//! `invariants.sql` must still return no rows and the booking table must hold exactly the
//! rows it held before. Run on a freshly seeded snapshot: `clinic faults <db|url>`.
//! The harness reads and writes only through the ORM; `raw` is used for the invariant
//! counts, `pg_terminate_backend` and the deferral switches, which have no typed form.

use std::time::{Duration, Instant};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{ConnectOptions, Dialect};
use serde_json::{json, Value};

use crate::schema::{Appointment, Patient};
use crate::steps::now;

const INVARIANTS: &str = include_str!("../invariants.sql");
const BOUND: Duration = Duration::from_secs(10);

/// `(id, sql)` of every invariant block.
fn invariants() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for line in INVARIANTS.lines() {
        if let Some(id) = line.strip_prefix("-- @id ") {
            out.push((id.trim().to_owned(), String::new()));
        } else if !line.starts_with("--")
            && !line.trim().is_empty()
            && let Some((_, sql)) = out.last_mut()
        {
            sql.push_str(line);
            sql.push(' ');
        }
    }
    out
}

/// Every invariant returns zero rows; the number of failing ones is returned.
async fn broken(db: &Db) -> Vec<String> {
    let mut bad = vec![];
    for (id, sql) in invariants() {
        let sql = sql.trim().trim_end_matches(';').to_owned();
        let (n,): (i64,) = raw::query(&format!("SELECT COUNT(*) FROM ({sql}) q"))
            .one()
            .on(db)
            .await
            .expect("invariant query");
        if n != 0 {
            bad.push(id);
        }
    }
    bad
}

async fn appointments(db: &Db) -> i64 {
    let (n,): (i64,) = raw::query("SELECT COUNT(*) FROM appointments")
        .one()
        .on(db)
        .await
        .expect("count");
    n
}

/// The pool still serves a query and the invariants hold.
async fn healthy(db: &Db, before: i64) -> Value {
    let bad = broken(db).await;
    assert!(bad.is_empty(), "invariants broken: {bad:?}");
    let after = appointments(db).await;
    assert_eq!(after, before, "a failed block left rows behind");
    json!({"invariants_broken": bad.len(), "appointments_unchanged": true})
}

async fn insert(
    tx: &loco_orm::exec::Transaction<'_>,
    patient: i64,
    hour: u32,
) -> Result<i64, loco_orm::Error> {
    let start: Timestamp = format!("2026-06-01T{hour:02}:00:00Z").parse().unwrap();
    let a = Appointment::new()
        .set(Appointment::provider_id, 1)
        .set(Appointment::patient_id, patient)
        .set(Appointment::starts_at, start)
        .set(Appointment::ends_at, start + chrono::Duration::minutes(30))
        .set(Appointment::status, "booked".to_string())
        .set(Appointment::reason, Some("checkup".to_string()))
        .set(Appointment::cancelled_at, None)
        .set(Appointment::cancel_reason, None)
        .set(Appointment::created_at, now())
        .create()
        .on(tx)
        .await?;
    Ok(*a.id.get())
}

async fn first_patient(db: &Db) -> i64 {
    *Patient::filter(Patient::id.gt(Id::new(0)))
        .first()
        .on(db)
        .await
        .unwrap()
        .expect("seeded patient")
        .id
        .get()
}

/// F1 a block loses its connection after it has written. PostgreSQL: the backend is
/// terminated from a second session. SQLite has no server to kill: the future is dropped
/// at the same point, which is how a cancelled request or a crashed worker ends a block.
async fn f1(url: &str, db: &Db) -> Value {
    let before = appointments(db).await;
    let patient = first_patient(db).await;
    let started = Instant::now();
    let out: Result<(), loco_orm::Error> = if db.dialect() == Dialect::Postgres {
        let admin = Db::connect(url).await.expect("admin");
        let r = db
            .transaction::<_, _, loco_orm::Error>(async |tx| {
                insert(tx, patient, 9).await?;
                let (pid,): (i32,) = raw::query("SELECT pg_backend_pid()").one().on(tx).await?;
                let (gone,): (bool,) = raw::query("SELECT pg_terminate_backend($1)")
                    .bind(pid)
                    .one()
                    .on(&admin)
                    .await?;
                assert!(gone);
                insert(tx, patient, 10).await?;
                Ok(())
            })
            .await;
        admin.close().await;
        r
    } else {
        let tx = db.begin().await.expect("begin");
        insert(&tx, patient, 9).await.expect("insert");
        drop(tx);
        Err(loco_orm::Error::RolledBack)
    };
    assert!(started.elapsed() < BOUND, "hung");
    let err = out.expect_err("a killed block must fail");
    let retryable = err.is_retryable();
    let label = if db.dialect() == Dialect::Postgres {
        err.label()
    } else {
        "cancelled"
    };
    let mut value = healthy(db, before).await;
    // The block retried whole lands, and the invariants still hold with the new row.
    let id = db
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            let a = insert(tx, patient, 9).await?;
            insert(tx, patient, 10).await?;
            Ok(a)
        })
        .await
        .expect("retry lands");
    assert!(id > 0);
    assert_eq!(appointments(db).await, before + 2);
    assert!(broken(db).await.is_empty());
    value["error"] = json!(label);
    value["retryable"] = json!(retryable);
    value["retry_landed"] = json!(true);
    remove(db, 9).await;
    remove(db, 10).await;
    value
}

/// Delete the fault-run appointment at `hour` so the next scenario starts clean.
async fn remove(db: &Db, hour: u32) {
    let start: Timestamp = format!("2026-06-01T{hour:02}:00:00Z").parse().unwrap();
    let row = Appointment::filter(Appointment::starts_at.eq(start))
        .first()
        .on(db)
        .await
        .expect("find")
        .expect("fault row");
    row.destroy().on(db).await.expect("cleanup");
}

/// F2 the commit itself fails: the booking row refers to a patient that does not exist and
/// the foreign key is checked at commit (SQLite `defer_foreign_keys`, PostgreSQL a deferred
/// constraint). The row is visible inside the block, absent after.
async fn f2(db: &Db) -> Value {
    let before = appointments(db).await;
    let pg = db.dialect() == Dialect::Postgres;
    if pg {
        raw::execute("ALTER TABLE appointments ALTER CONSTRAINT fk_appointments_patient_id DEFERRABLE INITIALLY DEFERRED")
            .run()
            .on(db)
            .await
            .expect("defer fk");
    }
    let tx = db.begin().await.expect("begin");
    if !pg {
        raw::execute("PRAGMA defer_foreign_keys = ON")
            .run()
            .on(&tx)
            .await
            .expect("pragma");
    }
    let id = insert(&tx, 9_999_999, 11)
        .await
        .expect("insert is deferred");
    let inside = Appointment::filter(Appointment::id.eq(Id::new(id)))
        .count()
        .on(&tx)
        .await
        .expect("count");
    let err = tx.commit().await.expect_err("commit must fail");
    if pg {
        raw::execute(
            "ALTER TABLE appointments ALTER CONSTRAINT fk_appointments_patient_id NOT DEFERRABLE",
        )
        .run()
        .on(db)
        .await
        .expect("restore fk");
    }
    let mut value = healthy(db, before).await;
    value["visible_inside"] = json!(inside);
    value["error"] = json!(err.label());
    value["retryable"] = json!(err.is_retryable());
    // The same block again on the immediate constraint fails at the statement, not at commit.
    let again = db
        .transaction::<_, _, loco_orm::Error>(async |tx| insert(tx, 9_999_999, 11).await)
        .await
        .expect_err("immediate fk");
    value["immediate_error"] = json!(again.label());
    assert_eq!(appointments(db).await, before);
    value
}

/// F3 the pool is exhausted: every connection is checked out, so a booking
/// times out typed, within the acquire timeout, and nothing it did is applied.
async fn f3(url: &str) -> Value {
    let opts = ConnectOptions::new(url.to_owned())
        .max_connections(2)
        .acquire_timeout(Duration::from_millis(300))
        .clock(loco_orm::FixedClock(now()));
    let db = Db::connect_with(opts).await.expect("connect");
    let before = appointments(&db).await;
    let patient = first_patient(&db).await;
    // Two checked-out connections (a held pool slot each, as a slow request would hold one).
    let a = db.acquire().await.expect("hold a");
    let b = db.acquire().await.expect("hold b");
    raw::execute("SELECT 1").run().on(&a).await.expect("a live");
    raw::execute("SELECT 1").run().on(&b).await.expect("b live");
    let started = Instant::now();
    let waiters: Vec<_> = (0..6)
        .map(|i| {
            let db = db.clone();
            tokio::spawn(async move {
                db.clone()
                    .scope_with(move || async move {
                        db.transaction::<_, _, loco_orm::Error>(async |tx| {
                            insert(tx, patient, 12 + i).await
                        })
                        .await
                    })
                    .await
            })
        })
        .collect();
    let mut labels = vec![];
    for w in waiters {
        let e = w.await.expect("no panic").expect_err("pool is full");
        assert!(e.is_retryable());
        labels.push(e.label());
    }
    assert!(started.elapsed() < Duration::from_secs(5), "waiters hung");
    drop(a);
    drop(b);
    let mut value = healthy(&db, before).await;
    let landed = db
        .transaction::<_, _, loco_orm::Error>(async |tx| insert(tx, patient, 12).await)
        .await
        .expect("served after release");
    assert!(landed > 0);
    assert!(broken(&db).await.is_empty());
    remove(&db, 12).await;
    value["errors"] = json!(labels);
    value["served_after_release"] = json!(true);
    db.close().await;
    value
}

/// A schema-only database (PG tier) has no rows: give it one provider and one patient.
async fn fixtures(db: &Db) {
    let (n,): (i64,) = raw::query("SELECT COUNT(*) FROM providers")
        .one()
        .on(db)
        .await
        .unwrap();
    if n == 0 {
        raw::execute(
            "INSERT INTO providers (id, name, specialty, active) VALUES (1, 'Fault P', 'gp', true)",
        )
        .run()
        .on(db)
        .await
        .unwrap();
        raw::execute("INSERT INTO patients (id, mrn, name, born_on, created_at, updated_at) VALUES (1, 'F-1', 'Fault Q', '1990-01-01', '2026-03-01 12:00:00', '2026-03-01 12:00:00')")
            .run()
            .on(db)
            .await
            .unwrap();
    }
}

pub async fn run(url: &str) {
    let opts = ConnectOptions::new(url.to_owned())
        .max_connections(4)
        .clock(loco_orm::FixedClock(now()));
    let db = Db::connect_with(opts).await.expect("connect");
    fixtures(&db).await;
    assert!(broken(&db).await.is_empty(), "the snapshot is not clean");
    let mut out = vec![("F1_kill_mid_transaction", f1(url, &db).await)];
    out.push(("F2_commit_fails", f2(&db).await));
    out.push(("F3_pool_timeout", f3(url).await));
    for (id, v) in out {
        println!("{}", json!({"fault": id, "value": v}));
    }
    db.close().await;
}
