//! Workload steps for the `txcallbacks` app: when the save, commit and rollback callbacks run,
//! through nested transactions and savepoints, double saves, destroys and a raising `after_commit`.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_log, Note};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("T01", |db| Box::pin(t01(db))),
    ("T02", |db| Box::pin(t02(db))),
    ("T03", |db| Box::pin(t03(db))),
    ("T04", |db| Box::pin(t04(db))),
    ("T05", |db| Box::pin(t05(db))),
    ("T06", |db| Box::pin(t06(db))),
    ("T07", |db| Box::pin(t07(db))),
];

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

/// T01 a write outside a transaction commits at once: save, then the commit callback.
async fn t01(db: &Db) -> Value {
    take_log();
    let n = make(db, "a").await;
    let created = take_log();
    let n = n.change().set(Note::title, "a2").update(db).await.unwrap();
    let updated = take_log();
    n.destroy(db).await.unwrap();
    let destroyed = take_log();
    json!({"create": created, "update": updated, "destroy": destroyed, "titles": titles(db).await})
}

/// T02 two writes in one transaction: the commit callbacks run after the block, not before.
async fn t02(db: &Db) -> Value {
    take_log();
    let during = db
        .transaction(async |tx| {
            make(tx, "x").await;
            make(tx, "y").await;
            Ok::<_, Error>(take_log())
        })
        .await
        .unwrap();
    json!({"inside": during, "after_commit": take_log()})
}

/// T03 a savepoint (`requires_new: true`) rolled back: only its record rolls back.
async fn t03(db: &Db) -> Value {
    take_log();
    let out = db
        .transaction(async |tx| {
            make(tx, "outer1").await;
            let inner: Result<(), Error> = tx
                .transaction(async |sp| {
                    make(sp, "inner").await;
                    Err(Error::RolledBack)
                })
                .await;
            make(tx, "outer2").await;
            Ok::<_, Error>(inner.is_err())
        })
        .await
        .unwrap();
    json!({"inner_failed": out, "events": take_log(), "titles": titles(db).await})
}

/// T04 a nested block without `requires_new` joins the parent: nothing to roll back separately.
async fn t04(db: &Db) -> Value {
    take_log();
    db.transaction(async |tx| {
        make(tx, "outer").await;
        // `transaction { .. raise ActiveRecord::Rollback }` joined to the parent: swallowed, no rollback.
        make(tx, "joined").await;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    json!({"events": take_log(), "titles": titles(db).await})
}

/// T05 a record saved twice in one transaction, and created then destroyed in it.
async fn t05(db: &Db) -> Value {
    take_log();
    db.transaction(async |tx| {
        let n = make(tx, "twice").await;
        n.change()
            .set(Note::title, "twice2")
            .update(tx)
            .await
            .unwrap();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    let created_then_updated = take_log();
    let existing = Note::find(Id::new(1), db).await.unwrap();
    db.transaction(async |tx| {
        let n = existing
            .change()
            .set(Note::title, "seed one b")
            .update(tx)
            .await
            .unwrap();
        n.change()
            .set(Note::title, "seed one c")
            .update(tx)
            .await
            .unwrap();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    let updated_twice = take_log();
    db.transaction(async |tx| {
        let n = make(tx, "gone").await;
        n.destroy(tx).await.unwrap();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    let created_then_destroyed = take_log();
    json!({"created_then_updated": created_then_updated, "updated_twice": updated_twice,
           "created_then_destroyed": created_then_destroyed})
}

/// T06 a raise inside `after_commit`: the row is stored, the error leaves the block.
async fn t06(db: &Db) -> Value {
    take_log();
    let before = titles(db).await.len();
    let out = db
        .transaction(async |tx| {
            make(tx, "boom").await;
            Ok::<_, Error>(())
        })
        .await;
    json!({"error": out.is_err(), "events": take_log(), "stored": titles(db).await.len() - before})
}

/// T07 a rolled-back transaction leaves no row; the callbacks name the record that rolled back.
async fn t07(db: &Db) -> Value {
    take_log();
    let before = titles(db).await.len();
    let out: Result<(), Error> = db
        .transaction(async |tx| {
            let n = make(tx, "doomed").await;
            let _ = n.id;
            Err(Error::RolledBack)
        })
        .await;
    json!({"error": out.is_err(), "events": take_log(), "stored": titles(db).await.len() - before})
}
