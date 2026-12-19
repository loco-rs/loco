//! Workload steps. Each returns the JSON `value` of CONVENTIONS section 3.

use std::future::Future;
use std::pin::Pin;

use loco_orm::excluded;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("C01", |db| Box::pin(c01(db))),
    ("C02", |db| Box::pin(c02(db))),
    ("C03", |db| Box::pin(c03(db))),
    ("C04", |db| Box::pin(c04(db))),
    ("C05", |db| Box::pin(c05(db))),
    ("C06", |db| Box::pin(c06(db))),
    ("C07", |db| Box::pin(c07(db))),
    ("C08", |db| Box::pin(c08(db))),
    ("C09", |db| Box::pin(c09(db))),
];

/// `{error: stale, model, action}`: what Rails' `StaleObjectError` carries (`record`, `attempted_action`).
fn detail(e: &Error) -> Value {
    match e {
        Error::Stale { model, action, .. } => {
            json!({"error": "stale", "model": model, "action": action})
        }
        other => json!({"error": format!("{other}")}),
    }
}

fn immediate() -> TxOptions {
    TxOptions::new().immediate()
}

async fn version(db: &Db, id: i64) -> i32 {
    Account::find(Id::new(id), db).await.unwrap().lock_version
}

/// C01 a second copy loses: update and touch name the model and the attempted action.
async fn c01(db: &Db) -> Value {
    let one = Account::find(Id::new(1), db).await.unwrap();
    let two = Account::find(Id::new(1), db).await.unwrap();
    one.change()
        .set(Account::balance, 101)
        .update(db)
        .await
        .unwrap();
    let upd = two
        .change()
        .set(Account::balance, 102)
        .update(db)
        .await
        .map(|_| ())
        .unwrap_err();
    let touch = two.touch(db).await.map(|_| ()).unwrap_err();
    json!({"update": detail(&upd), "touch": detail(&touch), "version": version(db, 1).await, "balance": Account::find(Id::new(1), db).await.unwrap().balance})
}

/// C02 a stale destroy fails and leaves the row; a fresh one deletes it.
async fn c02(db: &Db) -> Value {
    let one = Account::find(Id::new(6), db).await.unwrap();
    let two = Account::find(Id::new(6), db).await.unwrap();
    one.change()
        .set(Account::balance, 1)
        .update(db)
        .await
        .unwrap();
    let del = two.destroy(db).await.unwrap_err();
    let still = Account::find_by(Account::id.eq(Id::new(6)), db)
        .await
        .unwrap()
        .is_some();
    let fresh = Account::find(Id::new(6), db).await.unwrap();
    fresh.destroy(db).await.unwrap();
    let gone = Account::find_by(Account::id.eq(Id::new(6)), db)
        .await
        .unwrap()
        .is_none();
    json!({"destroy": detail(&del), "row_still_there": still, "then_gone": gone})
}

/// C03 the retry loop: a rival writes between the read and the write of the first attempt.
async fn c03(db: &Db) -> Value {
    let mut attempts = 0;
    let done = loop {
        attempts += 1;
        let rec = Account::find(Id::new(2), db).await.unwrap();
        if attempts == 1 {
            let rival = Account::find(Id::new(2), db).await.unwrap();
            rival
                .change()
                .set(Account::balance, rival.balance + 10)
                .update(db)
                .await
                .unwrap();
        }
        match rec
            .change()
            .set(Account::balance, rec.balance + 5)
            .update(db)
            .await
        {
            Ok(done) => break done,
            Err(Error::Stale { .. }) if attempts < 5 => continue,
            Err(e) => panic!("{e}"),
        }
    };
    json!({"attempts": attempts, "balance": done.balance, "version": done.lock_version})
}

/// C04 what moves `lock_version`. Order: the call sequence.
async fn c04(db: &Db) -> Value {
    let id = Id::<Account>::new(3);
    let mut seen = vec![];
    // `update_columns`: no callbacks, no version
    Account::filter(Account::id.eq(id))
        .change()
        .set(Account::balance, 5)
        .keep_version()
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    seen.push(("update_columns", version(db, 3).await));
    let rec = Account::find(id, db).await.unwrap();
    rec.touch(db).await.unwrap();
    seen.push(("touch", version(db, 3).await));
    Account::counters([id])
        .add(Account::hits, 1)
        .update(db)
        .await
        .unwrap();
    seen.push(("increment", version(db, 3).await));
    Account::filter(Account::id.eq(id))
        .change()
        .set(Account::balance, 9)
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    seen.push(("update_all_hash", version(db, 3).await));
    Account::filter(Account::id.eq(id))
        .change()
        .set(Account::balance, Account::balance + 1)
        .keep_version()
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    seen.push(("update_all_sql", version(db, 3).await));
    let fresh = Account::find(id, db).await.unwrap();
    fresh
        .change()
        .set(Account::balance, 11)
        .update(db)
        .await
        .unwrap();
    seen.push(("update", version(db, 3).await));
    json!(seen)
}

/// C05 a record that says which version the row must hold.
async fn c05(db: &Db) -> Value {
    let rec = Account::find(Id::new(4), db).await.unwrap();
    let wrong = rec
        .change()
        .set(Account::balance, 1)
        .expect_lock_version(99)
        .update(db)
        .await
        .map(|_| ())
        .unwrap_err();
    let after_wrong = version(db, 4).await;
    let ok = rec
        .change()
        .set(Account::balance, 2)
        .expect_lock_version(i64::from(rec.lock_version))
        .update(db)
        .await
        .unwrap();
    json!({"wrong": detail(&wrong), "version_after_wrong": after_wrong, "ok_balance": ok.balance, "ok_version": ok.lock_version})
}

/// C06 two tasks upsert the same keys: one row per key, every increment counted.
async fn c06(db: &Db) -> Value {
    async fn task(db: &Db) {
        for _ in 0..10 {
            for name in ["hot", "existing"] {
                Setting::upsert(
                    Setting::new()
                        .set(Setting::name, name)
                        .set(Setting::hits, 1),
                )
                .on_conflict(Setting::name)
                .set(Setting::hits, Setting::hits + excluded(Setting::hits))
                .run(db)
                .await
                .unwrap();
            }
        }
    }
    tokio::join!(task(db), task(db));
    let rows = Setting::query().order(Setting::name).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|s| json!([s.name, s.hits]))
        .collect::<Vec<_>>())
}

/// C07 `with_lock` re-reads the row under the lock: the in-memory copy was stale.
async fn c07(db: &Db) -> Value {
    let mem = Account::find(Id::new(5), db).await.unwrap();
    let other = Account::find(Id::new(5), db).await.unwrap();
    other
        .change()
        .set(Account::balance, 77)
        .update(db)
        .await
        .unwrap();
    let seen: Result<(i32, i32)> = db
        .with_lock(&mem, immediate(), async |tx, locked: Account| {
            let updated = locked
                .change()
                .set(Account::balance, locked.balance + 1)
                .update(tx)
                .await?;
            Ok((locked.balance, updated.balance))
        })
        .await;
    let (locked_balance, written) = seen.unwrap();
    json!({"in_memory": mem.balance, "locked": locked_balance, "written": written, "stored": Account::find(Id::new(5), db).await.unwrap().balance})
}

/// C08 two tasks add to one balance under `with_lock`: nothing is lost.
async fn c08(db: &Db) -> Value {
    async fn task(db: &Db) {
        for _ in 0..10 {
            let row = Account::find(Id::new(5), db).await.unwrap();
            let r: Result<()> = db
                .with_lock(
                    &row,
                    TxOptions::new().immediate(),
                    async |tx, locked: Account| {
                        locked
                            .change()
                            .set(Account::balance, locked.balance + 1)
                            .update(tx)
                            .await?;
                        Ok(())
                    },
                )
                .await;
            r.unwrap();
        }
    }
    let before = Account::find(Id::new(5), db).await.unwrap();
    tokio::join!(task(db), task(db));
    let after = Account::find(Id::new(5), db).await.unwrap();
    json!({"added": after.balance - before.balance, "versions": after.lock_version - before.lock_version})
}

/// C09 session advisory locks across two connections: try, blocking, release (PostgreSQL only).
async fn c09(db: &Db) -> Value {
    let a = db.acquire().await.unwrap();
    let b = db.acquire().await.unwrap();
    if db.dialect() != loco_orm::Dialect::Postgres {
        let e = a.advisory_lock(42).await.unwrap_err();
        return json!({"advisory": if matches!(e, Error::Unsupported { .. }) { "unsupported" } else { "other" }});
    }
    let a_takes = a.advisory_lock(42).await.unwrap();
    let b_refused = b.advisory_lock(42).await.unwrap();
    // blocking: B waits until A lets go; the log order cannot be anything else
    let log = std::sync::Mutex::new(Vec::<&str>::new());
    let waiter = async {
        b.advisory_lock_wait(42).await.unwrap();
        log.lock().unwrap().push("b_acquired");
    };
    let releaser = async {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        log.lock().unwrap().push("a_released");
        a.release_advisory_lock(42).await.unwrap();
    };
    tokio::join!(waiter, releaser);
    let b_releases = b.release_advisory_lock(42).await.unwrap();
    let b_again = b.release_advisory_lock(42).await.unwrap();
    let a_retakes = a.advisory_lock(42).await.unwrap();
    a.release_advisory_lock(42).await.unwrap();
    json!({"a_takes": a_takes, "b_refused_try": !b_refused, "order": log.into_inner().unwrap(), "b_releases": b_releases,
           "b_release_again": b_again, "a_retakes": a_retakes})
}
