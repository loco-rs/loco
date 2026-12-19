//! Locks steps K01..K17 (D1846): row locks, optimistic locking, `lock_version` on bulk writes and
//! `touch`, isolation levels, savepoints and advisory locks. PostgreSQL-only features print
//! `{"unsupported": true}` on SQLite on both sides.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect, Isolation, TxOptions};
use serde_json::{json, Value};

use crate::schema::{Account, Entry};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "K01" => k01, "K02" => k02, "K03" => k03, "K04" => k04, "K05" => k05, "K06" => k06,
    "K07" => k07, "K08" => k08, "K09" => k09, "K10" => k10, "K11" => k11, "K12" => k12,
    "K13" => k13, "K14" => k14, "K15" => k15, "K16" => k16, "K17" => k17,
}

fn now() -> Timestamp {
    chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap()
}

fn aid(n: i64) -> Id<Account> {
    Id::from(n)
}

fn acct(a: &Account) -> Value {
    json!({"id": a.id.into_inner(), "balance": a.balance, "v": a.lock_version})
}

fn label<T>(r: &Result<T>) -> Value {
    match r {
        Ok(_) => Value::Null,
        Err(e) => json!(e.label()),
    }
}

async fn find(id: i64, _db: &Db) -> Account {
    Account::find(id).await.unwrap()
}

async fn entry(note: &str, tx: &impl Writes<Entry>) -> Result<()> {
    Entry::new()
        .set(Entry::account_id, Id::<Account>::from(1))
        .set(Entry::delta, 1)
        .set(Entry::note, note)
        .set(Entry::created_at, now())
        .create()
        .on(tx)
        .await
        .map(|_| ())
}

async fn notes(prefix: &str, _db: &Db) -> Value {
    let rows: Vec<Entry> = Entry::filter(Entry::note.starts_with(prefix))
        .order(Entry::id)
        .all()
        .await
        .unwrap();
    json!(rows.iter().map(|e| e.note.clone()).collect::<Vec<_>>())
}

/// K01 with_lock: re-read the row `FOR UPDATE` inside a transaction, change it, save.
async fn k01(db: &Db) -> Value {
    let a = find(1, db).await;
    db.with_lock(&a, TxOptions::new(), async |tx, locked: Account| {
        let balance = locked.balance + 50;
        locked
            .change()
            .set(Account::balance, balance)
            .update()
            .on(tx)
            .await?;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    acct(&find(1, db).await)
}

/// K02 lock SQL: `FOR UPDATE` on PostgreSQL, nothing on SQLite.
async fn k02(db: &Db) -> Value {
    let d = db.dialect();
    let update = Query::<Account>::new()
        .filter(Account::id.eq(aid(1)))
        .lock()
        .to_sql(d)
        .unwrap();
    let share = Query::<Account>::new()
        .filter(Account::id.eq(aid(1)))
        .for_share()
        .to_sql(d)
        .unwrap();
    json!({
        "update": update.contains("FOR UPDATE"),
        "update_true": update.contains("FOR UPDATE"),
        "share": share.contains("FOR SHARE"),
    })
}

/// K03 lock!: a fresh read of the row inside the lock.
async fn k03(db: &Db) -> Value {
    let a = find(2, db).await;
    Account::filter(Account::id.eq(aid(2)))
        .change()
        .set(Account::balance, 250)
        .update_all()
        .await
        .unwrap();
    let before = a.balance;
    let locked = db
        .transaction(async |tx| Query::<Account>::new().lock().find(a.id).on(tx).await)
        .await
        .unwrap();
    json!({"before": before, "locked": acct(&locked)})
}

/// K04 optimistic conflict.
async fn k04(db: &Db) -> Value {
    let h1 = find(3, db).await;
    let h2 = find(3, db).await;
    let first = h1
        .change()
        .set(Account::balance, 310)
        .update()
        .await
        .unwrap();
    let lost = h2.change().set(Account::balance, 320).update().await;
    json!({"first": acct(&first), "lost": label(&lost), "now": acct(&find(3, db).await)})
}

/// K05 retry after a stale write, from a fresh read.
async fn k05(db: &Db) -> Value {
    let mut attempts = 0;
    loop {
        attempts += 1;
        let a = find(4, db).await;
        if attempts == 1 {
            find(4, db)
                .await
                .change()
                .set(Account::balance, 410)
                .update()
                .await
                .unwrap();
        }
        match a
            .change()
            .set(Account::balance, a.balance + 5)
            .update()
            .await
        {
            Ok(_) => break,
            Err(_) if attempts < 3 => {}
            Err(e) => panic!("{e}"),
        }
    }
    json!({"attempts": attempts, "now": acct(&find(4, db).await)})
}

/// K06 lock_version on update_all (untouched) and update_counters (moved).
async fn k06(db: &Db) -> Value {
    Account::filter(Account::id.eq(aid(5)))
        .change()
        .set(Account::balance, 501)
        .update_all()
        .await
        .unwrap();
    let after_update_all = find(5, db).await.lock_version;
    Account::counters([Id::<Account>::from(5)])
        .add(Account::balance, 1)
        .update()
        .await
        .unwrap();
    json!({"update_all": after_update_all, "counters": acct(&find(5, db).await)})
}

/// K07 touch moves the lock version.
async fn k07(db: &Db) -> Value {
    let a = find(1, db).await;
    let touched = a.touch().await.unwrap();
    json!({"before": a.lock_version, "after": touched.lock_version, "stored": find(1, db).await.lock_version})
}

/// K08 a stale delete.
async fn k08(db: &Db) -> Value {
    let h1 = find(2, db).await;
    let h2 = find(2, db).await;
    h1.change().set(Account::balance, 1).update().await.unwrap();
    let lost = h2.destroy().await;
    let exists = Account::filter(Account::id.eq(aid(2)))
        .exists()
        .await
        .unwrap();
    json!({"lost": label(&lost), "exists": exists, "now": acct(&find(2, db).await)})
}

/// K09 an error in with_lock rolls the block back.
async fn k09(db: &Db) -> Value {
    let a = find(3, db).await;
    let before = a.balance;
    let r = db
        .with_lock(&a, TxOptions::new(), async |tx, locked: Account| {
            locked
                .change()
                .set(Account::balance, 0)
                .update()
                .on(tx)
                .await?;
            Err::<(), Error>(Error::Configuration("boom".into()))
        })
        .await;
    json!({"raised": r.is_err(), "before": before, "now": find(3, db).await.balance})
}

/// K10 requires_new + rollback: the savepoint only.
async fn k10(db: &Db) -> Value {
    db.transaction(async |tx| {
        entry("k10-outer", tx).await?;
        let _ = tx
            .transaction(async |sp| {
                entry("k10-inner", sp).await?;
                Err::<(), Error>(Error::Configuration("rollback".into()))
            })
            .await;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    notes("k10-", db).await
}

/// K11 two savepoint levels.
async fn k11(db: &Db) -> Value {
    db.transaction(async |tx| {
        entry("k11-outer", tx).await?;
        let _ = tx
            .transaction(async |sp1| {
                entry("k11-i1", sp1).await?;
                let _ = sp1
                    .transaction(async |sp2| {
                        entry("k11-i2", sp2).await?;
                        Err::<(), Error>(Error::Configuration("rollback".into()))
                    })
                    .await;
                Ok::<_, Error>(())
            })
            .await;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    notes("k11-", db).await
}

/// K12 an error inside a savepoint, handled in the outer block.
async fn k12(db: &Db) -> Value {
    db.transaction(async |tx| {
        entry("k12-a", tx).await?;
        let _ = tx
            .transaction(async |sp| {
                entry("k12-b", sp).await?;
                Err::<(), Error>(Error::Configuration("argument".into()))
            })
            .await;
        entry("k12-c", tx).await?;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    notes("k12-", db).await
}

/// K13 an outer rollback takes a released savepoint with it.
async fn k13(db: &Db) -> Value {
    let _ = db
        .transaction(async |tx| {
            entry("k13-outer", tx).await?;
            tx.transaction(async |sp| entry("k13-inner", sp).await)
                .await?;
            Err::<(), Error>(Error::Configuration("rollback".into()))
        })
        .await;
    notes("k13-", db).await
}

async fn isolation_step(level: Isolation, db: &Db) -> Value {
    let r = db
        .transaction_with(TxOptions::new().isolation(level), async |tx| {
            let level: (String,) = raw::query("SHOW transaction_isolation")
                .one()
                .on(tx)
                .await?;
            Ok::<_, Error>(level.0)
        })
        .await;
    match r {
        Ok(level) => json!({"level": level}),
        Err(Error::TransactionIsolation(_)) => json!({"unsupported": true}),
        Err(e) => panic!("{e}"),
    }
}

/// K14 serializable (PostgreSQL; SQLite refuses).
async fn k14(db: &Db) -> Value {
    isolation_step(Isolation::Serializable, db).await
}

/// K15 repeatable read (PostgreSQL; SQLite refuses).
async fn k15(db: &Db) -> Value {
    isolation_step(Isolation::RepeatableRead, db).await
}

/// K16 advisory locks: a second session cannot take what the first holds.
async fn k16(db: &Db) -> Value {
    if db.dialect() != Dialect::Postgres {
        return json!({"unsupported": true});
    }
    let c1 = db.acquire().await.unwrap();
    let c2 = db.acquire().await.unwrap();
    let a = c1.advisory_lock(42).await.unwrap();
    let b = c2.advisory_lock(42).await.unwrap();
    c1.release_advisory_lock(42).await.unwrap();
    let b2 = c2.advisory_lock(42).await.unwrap();
    c2.release_advisory_lock(42).await.unwrap();
    json!({"first": a, "second": b, "after_release": b2})
}

/// K17 lock_version of a new row, an update, and a save with nothing to write.
async fn k17(db: &Db) -> Value {
    let a = Account::new()
        .set(Account::owner, "frank")
        .set(Account::balance, 1)
        .set(Account::created_at, now())
        .set(Account::updated_at, now())
        .create()
        .await
        .unwrap();
    let created = a.lock_version;
    let a = a.change().set(Account::balance, 2).update().await.unwrap();
    let updated = a.lock_version;
    let a = a.change().set(Account::balance, 2).update().await.unwrap();
    json!({"created": created, "updated": updated, "noop": a.lock_version, "stored": find(a.id.into_inner(), db).await.lock_version})
}
