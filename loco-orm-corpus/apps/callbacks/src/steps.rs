//! Workload steps. Each returns `{"log": [..callbacks in order..], ..}` (the SPEC defines the rest).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_log, Entry, Post};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "C01" => c01, "C02" => c02, "C03" => c03, "C04" => c04, "C05" => c05, "C06" => c06,
    "C07" => c07, "C08" => c08, "C09" => c09, "C10" => c10, "C11" => c11, "C12" => c12,
    "C13" => c13, "C14" => c14, "C15" => c15, "C16" => c16, "C17" => c17, "C18" => c18,
}

fn label<T>(r: &Result<T>) -> Value {
    json!(r.as_ref().err().map(|_| "failed"))
}

async fn post(db: &Db, title: &str) -> Post {
    Post::filter(Post::title.eq(title))
        .first()
        .await
        .unwrap()
        .unwrap()
}

async fn titles(db: &Db) -> Vec<String> {
    Post::query()
        .order(Post::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect()
}

/// A fresh post without its callbacks noise: written, then the log cleared.
async fn make(db: &Db, title: &str) -> Post {
    let p = Post::new()
        .set(Post::title, title)
        .set(Post::hits, 0)
        .create()
        .await
        .unwrap();
    take_log();
    p
}

/// C01 `create`: validation, save, create, around halves nested, then commit callbacks.
async fn c01(db: &Db) -> Value {
    take_log();
    let p = Post::new()
        .set(Post::title, "one")
        .set(Post::hits, 0)
        .create()
        .await;
    json!({"log": take_log(), "ok": p.is_ok()})
}

/// C02 `update` that changes a value.
async fn c02(db: &Db) -> Value {
    let p = make(db, "two").await;
    let r = p.change().set(Post::title, "two b").update().await;
    json!({"log": take_log(), "ok": r.is_ok()})
}

/// C03 `save` with nothing changed: callbacks run, no UPDATE, no `after_commit on: :update`.
async fn c03(db: &Db) -> Value {
    let p = make(db, "three").await;
    let r = p.change().set(Post::title, "three").update().await;
    json!({"log": take_log(), "ok": r.is_ok()})
}

/// C04 `destroy`.
async fn c04(db: &Db) -> Value {
    let p = make(db, "four").await;
    let r = p.destroy().await;
    json!({"log": take_log(), "ok": r.is_ok(), "left": titles(db).await.contains(&"four".to_string())})
}

/// C05 `touch`: `after_touch` and the commit callbacks; no validation or save callbacks.
async fn c05(db: &Db) -> Value {
    let p = make(db, "five").await;
    let r = p.touch().await;
    json!({"log": take_log(), "ok": r.is_ok()})
}

async fn halted(db: &Db, stage: &str) -> Value {
    take_log();
    let r = Post::new()
        .set(Post::title, format!("halt:{stage}"))
        .set(Post::hits, 0)
        .create()
        .await;
    let log = take_log();
    json!({"log": log, "failed": r.is_err(), "stored": titles(db).await.iter().any(|t| t.starts_with("halt:"))})
}

/// C06 `throw(:abort)` in `before_validation`.
async fn c06(db: &Db) -> Value {
    halted(db, "before_validation").await
}

/// C07 `throw(:abort)` in `before_save`.
async fn c07(db: &Db) -> Value {
    halted(db, "before_save").await
}

/// C08 `throw(:abort)` in `before_create`.
async fn c08(db: &Db) -> Value {
    halted(db, "before_create").await
}

/// C09 `throw(:abort)` in `before_update`: the row keeps its title.
async fn c09(db: &Db) -> Value {
    let p = make(db, "nine").await;
    let r = p
        .change()
        .set(Post::title, "halt:before_update")
        .update()
        .await;
    let log = take_log();
    json!({"log": log, "failed": r.is_err(), "title": post(db, "nine").await.title})
}

/// C10 `throw(:abort)` in `before_destroy`: the row stays.
async fn c10(db: &Db) -> Value {
    make(db, "halt:before_destroy").await.destroy().await.ok();
    let log = take_log();
    let p = make(db, "halt:before_destroy").await;
    let r = p.destroy().await;
    json!({"log": [log, take_log()], "failed": r.is_err(),
           "stored": titles(db).await.iter().filter(|t| *t == "halt:before_destroy").count()})
}

/// C11 `update_all`, `delete_all` skip every callback (no instantiation).
async fn c11(db: &Db) -> Value {
    make(db, "eleven").await;
    let stamp = chrono::NaiveDateTime::parse_from_str("2026-02-01 00:00:00", "%Y-%m-%d %H:%M:%S")
        .unwrap()
        .and_utc();
    let n = Post::filter(Post::title.eq("eleven"))
        .change()
        .set(Post::hits, 9)
        .set(Post::updated_at, stamp)
        .update_all()
        .await
        .unwrap();
    let d = Post::filter(Post::title.eq("eleven"))
        .delete_all()
        .await
        .unwrap();
    json!({"log": take_log(), "updated": n, "deleted": d})
}

/// C12 three writes in one transaction that commits: the commit callbacks of every record, in order.
async fn c12(db: &Db) -> Value {
    let a = make(db, "twelve-a").await;
    let b = make(db, "twelve-b").await;
    let r: Result<()> = db
        .transaction(async |tx| {
            Post::new()
                .set(Post::title, "twelve-new")
                .set(Post::hits, 0)
                .create()
                .await?;
            b.change().set(Post::title, "twelve-b2").update().await?;
            a.destroy().await?;
            Ok(())
        })
        .await;
    json!({"log": take_log(), "ok": r.is_ok()})
}

/// C13 the same writes in a transaction that rolls back: `after_rollback` per record, no commit ones.
async fn c13(db: &Db) -> Value {
    let a = make(db, "thirteen-a").await;
    let b = make(db, "thirteen-b").await;
    let r: Result<()> = db
        .transaction(async |tx| {
            Post::new()
                .set(Post::title, "thirteen-new")
                .set(Post::hits, 0)
                .create()
                .await?;
            b.change()
                .set(Post::title, "thirteen-b2")
                .update()
                .await?;
            a.destroy().await?;
            Err(Error::Configuration("rollback".into()))
        })
        .await;
    json!({"log": take_log(), "failed": r.is_err(),
           "titles": titles(db).await.iter().filter(|t| t.starts_with("thirteen")).cloned().collect::<Vec<_>>()})
}

/// C14 a savepoint (`requires_new`) rolled back inside a transaction that commits.
async fn c14(db: &Db) -> Value {
    let r: Result<()> = db
        .transaction(async |tx| {
            Post::new()
                .set(Post::title, "fourteen-outer")
                .set(Post::hits, 0)
                .create()
                .await?;
            let inner: Result<()> = tx
                .transaction(async |sp| {
                    Post::new()
                        .set(Post::title, "fourteen-inner")
                        .set(Post::hits, 0)
                        .create()
                        .await?;
                    Err(Error::Configuration("inner".into()))
                })
                .await;
            let _ = inner;
            Ok(())
        })
        .await;
    json!({"log": take_log(), "ok": r.is_ok(),
           "titles": titles(db).await.iter().filter(|t| t.starts_with("fourteen")).cloned().collect::<Vec<_>>()})
}

/// C15 an exception in `after_save`: the write and its transaction roll back, `after_rollback` runs.
async fn c15(db: &Db) -> Value {
    take_log();
    let r = Post::new()
        .set(Post::title, "raise")
        .set(Post::hits, 0)
        .create()
        .await;
    json!({"log": take_log(), "failed": r.is_err(), "stored": titles(db).await.iter().any(|t| t == "raise")})
}

/// C16 conditional callbacks: `if:` and `unless:` on a `before_save`.
async fn c16(db: &Db) -> Value {
    take_log();
    Post::new()
        .set(Post::title, "cond")
        .set(Post::hits, 0)
        .create()
        .await
        .unwrap();
    let a = take_log();
    Post::new()
        .set(Post::title, "plain")
        .set(Post::hits, 0)
        .create()
        .await
        .unwrap();
    let b = take_log();
    json!({"cond": a, "plain": b})
}

/// C17 `around_*` callbacks wrap the write, nested in registration order (create, update, destroy).
async fn c17(db: &Db) -> Value {
    let p = make(db, "seventeen").await;
    let p = p
        .change()
        .set(Post::title, "seventeen b")
        .update()
        .await
        .unwrap();
    let u = take_log();
    p.destroy().await.unwrap();
    json!({"update": u, "destroy": take_log()})
}

/// C18 a log table written from `after_save` lives and dies with the transaction.
async fn c18(db: &Db) -> Value {
    take_log();
    let before = Entry::query().count().await.unwrap();
    let fail: Result<()> = db
        .transaction(async |tx| {
            Post::new()
                .set(Post::title, "eighteen-a")
                .set(Post::hits, 0)
                .create()
                .await?;
            Err(Error::Configuration("rollback".into()))
        })
        .await;
    let after_fail = Entry::query().count().await.unwrap();
    Post::new()
        .set(Post::title, "eighteen-b")
        .set(Post::hits, 0)
        .create()
        .await
        .unwrap();
    let msgs: Vec<String> = Entry::query()
        .order(Entry::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.msg)
        .filter(|m| m.contains("eighteen"))
        .collect();
    let _ = label(&fail);
    take_log();
    json!({"rolled_back_added": after_fail - before, "msgs": msgs})
}
