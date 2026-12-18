//! Workload steps Z01..Z07 (D2105): commit callbacks with `on:` lists and their order, rollback
//! callbacks per action, a committed savepoint under a rolled-back outer transaction, and what a
//! transaction block returns.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_log, Note};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "Z01" => z01, "Z02" => z02, "Z03" => z03, "Z04" => z04, "Z05" => z05, "Z06" => z06, "Z07" => z07,
}

async fn titles(db: &Db) -> Vec<String> {
    Note::query()
        .order(Note::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|n| n.title)
        .collect()
}

async fn make(db: &impl Transact, title: &str) -> Note {
    Note::new()
        .set(Note::title, title)
        .create(db)
        .await
        .unwrap()
}

/// A block's outcome as Rails returns it: the value, or nil after `ActiveRecord::Rollback`.
fn returned<T: serde::Serialize>(r: Result<T, Error>) -> Value {
    match r {
        Ok(v) => json!(v),
        Err(Error::RolledBack) => Value::Null,
        Err(e) => json!({"error": e.label()}),
    }
}

/// Z01 `on: [:create, :update]`, `after_save_commit`, `after_create_commit`: which fire for which write, in order.
async fn z01(db: &Db) -> Value {
    take_log();
    let n = make(db, "a").await;
    let created = take_log();
    let n = n.change().set(Note::title, "a2").update(db).await.unwrap();
    let updated = take_log();
    n.destroy(db).await.unwrap();
    let destroyed = take_log();
    json!({"create": created, "update": updated, "destroy": destroyed})
}

/// Z02 created then updated in one transaction: the record was created there, so the create
/// commit callbacks run once and the update ones do not.
async fn z02(db: &Db) -> Value {
    take_log();
    db.transaction(async |tx| {
        let n = make(tx, "b").await;
        n.change().set(Note::title, "b2").update(tx).await.unwrap();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    let created_updated = take_log();
    let existing = Note::find(Id::new(1), db).await.unwrap();
    db.transaction(async |tx| {
        let n = existing
            .change()
            .set(Note::title, "seed one b")
            .update(tx)
            .await
            .unwrap();
        n.destroy(tx).await.unwrap();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    json!({"created_then_updated": created_updated, "updated_then_destroyed": take_log()})
}

/// Z03 rollback callbacks per action: a create, an update and a destroy rolled back.
async fn z03(db: &Db) -> Value {
    take_log();
    let created: Result<(), Error> = db
        .transaction(async |tx| {
            make(tx, "c").await;
            Err(Error::RolledBack)
        })
        .await;
    let create = take_log();
    let existing = Note::find(Id::new(2), db).await.unwrap();
    let updated: Result<(), Error> = db
        .transaction(async |tx| {
            existing
                .change()
                .set(Note::title, "seed two b")
                .update(tx)
                .await
                .unwrap();
            Err(Error::RolledBack)
        })
        .await;
    let update = take_log();
    let destroyed: Result<(), Error> = db
        .transaction(async |tx| {
            existing.destroy(tx).await.unwrap();
            Err(Error::RolledBack)
        })
        .await;
    json!({"create": create, "update": update, "destroy": take_log(), "returned": [returned(created), returned(updated), returned(destroyed)],
           "titles": titles(db).await})
}

/// Z04 a committed savepoint under a transaction that rolls back: both records roll back, no commit callback.
async fn z04(db: &Db) -> Value {
    take_log();
    let out: Result<(), Error> = db
        .transaction(async |tx| {
            make(tx, "outer").await;
            tx.transaction(async |sp| {
                make(sp, "inner").await;
                Ok::<_, Error>(())
            })
            .await?;
            Err(Error::RolledBack)
        })
        .await;
    json!({"returned": returned(out), "events": take_log(), "titles": titles(db).await})
}

/// Z05 a rollback in a savepoint inside a savepoint: only the innermost block's writes go.
async fn z05(db: &Db) -> Value {
    take_log();
    let out: Result<&str, Error> = db
        .transaction(async |tx| {
            make(tx, "l1").await;
            let mid = tx
                .transaction(async |sp| {
                    make(sp, "l2").await;
                    let inner: Result<(), Error> = sp
                        .transaction(async |sp2| {
                            make(sp2, "l3").await;
                            Err(Error::RolledBack)
                        })
                        .await;
                    make(sp, "l4").await;
                    Ok::<_, Error>(returned(inner))
                })
                .await?;
            let _ = mid;
            Ok("done")
        })
        .await;
    json!({"returned": returned(out), "events": take_log(), "titles": titles(db).await})
}

/// Z06 what a block returns: its value, a nested block's value, nil after a rollback.
async fn z06(db: &Db) -> Value {
    take_log();
    let plain: Result<i64, Error> = db
        .transaction(async |tx| {
            make(tx, "r1").await;
            Ok(42)
        })
        .await;
    let nested: Result<String, Error> = db
        .transaction(async |tx| {
            let inner: String = tx
                .transaction(async |sp| {
                    Ok::<_, Error>(format!("inner {}", make(sp, "r2").await.title))
                })
                .await?;
            Ok(format!("outer {inner}"))
        })
        .await;
    let rolled: Result<i64, Error> = db
        .transaction(async |tx| {
            make(tx, "r3").await;
            Err(Error::RolledBack)
        })
        .await;
    let failing: Result<i64, Error> = db
        .transaction(async |tx| {
            make(tx, "r4").await;
            Err(Error::Configuration("failure".into()))
        })
        .await;
    json!({"plain": returned(plain), "nested": returned(nested), "rolled": returned(rolled),
           "failing": failing.is_err(), "titles": titles(db).await, "events": take_log().len()})
}

/// Z07 destroy rolled back after the commit order: no commit callbacks ran for rolled-back writes.
async fn z07(db: &Db) -> Value {
    take_log();
    let _: Result<(), Error> = db
        .transaction(async |tx| {
            let a = make(tx, "d1").await;
            let b = make(tx, "d2").await;
            b.change().set(Note::title, "d2b").update(tx).await.unwrap();
            a.destroy(tx).await.unwrap();
            Err(Error::RolledBack)
        })
        .await;
    json!({"events": take_log(), "titles": titles(db).await})
}
