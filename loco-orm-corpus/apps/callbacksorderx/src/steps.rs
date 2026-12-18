//! Callbacksorderx steps O01..O08 (D2908): the order of callbacks around validation, with attributes altered.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_log, Post};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! { "O01" => o01, "O02" => o02, "O03" => o03, "O04" => o04, "O05" => o05, "O06" => o06, "O07" => o07, "O08" => o08 }

fn messages<T>(r: &Result<T>) -> Vec<String> {
    match r {
        Err(Error::Validation(v)) => v.full_messages(),
        _ => Vec::new(),
    }
}

async fn make(db: &Db, title: &str) -> Post {
    let p = Post::new()
        .set(Post::title, title)
        .set(Post::hits, 0)
        .create(db)
        .await
        .unwrap();
    take_log();
    p
}

/// O01 a valid create: initialization, validation callbacks, save, create, commit.
async fn o01(db: &Db) -> Value {
    take_log();
    let p = Post::new()
        .set(Post::title, "one")
        .set(Post::hits, 0)
        .create(db)
        .await;
    let title = p.as_ref().map(|p| p.title.clone()).ok();
    json!({"log": take_log(), "ok": p.is_ok(), "title": title})
}

/// O02 `before_validation` rewrites the title; the rewritten value is stored.
async fn o02(db: &Db) -> Value {
    take_log();
    let p = Post::new()
        .set(Post::title, "  spaced out ")
        .set(Post::hits, 0)
        .create(db)
        .await
        .unwrap();
    let log = take_log();
    let stored = Post::find(p.id, db).await.unwrap().title;
    take_log();
    json!({"log": log, "ok": true, "stored": stored})
}

/// O03 a create that fails validation: no save callbacks, nothing stored.
async fn o03(db: &Db) -> Value {
    take_log();
    let p = Post::new()
        .set(Post::title, "bad")
        .set(Post::hits, 0)
        .create(db)
        .await;
    let log = take_log();
    json!({"log": log, "ok": p.is_ok(), "errors": messages(&p), "count": Post::query().count(db).await.unwrap()})
}

/// O04 an update that fails validation keeps the stored title.
async fn o04(db: &Db) -> Value {
    let p = make(db, "four").await;
    let r = p.clone().change().set(Post::title, "bad").update(db).await;
    let log = take_log();
    json!({"log": log, "ok": r.is_ok(), "errors": messages(&r), "stored": Post::find(p.id, db).await.unwrap().title})
}

/// O05 `valid?` alone runs the validation callbacks and nothing else.
async fn o05(_db: &Db) -> Value {
    let shape = Post::new().set(Post::title, " check ").set(Post::hits, 0);
    take_log();
    let r = shape.validate();
    json!({"log": take_log(), "ok": r.is_ok()})
}

/// O06 a read: `after_find` then `after_initialize` per row.
async fn o06(db: &Db) -> Value {
    take_log();
    Post::query()
        .order(Post::id)
        .limit(2)
        .all(db)
        .await
        .unwrap();
    let all = take_log();
    Post::find(Id::new(1), db).await.unwrap();
    let one = take_log();
    json!({"all": all, "one": one})
}

/// O07 an update through the changeset: the callback rewrites the title it was given.
async fn o07(db: &Db) -> Value {
    let p = make(db, "seven").await;
    let r = p
        .clone()
        .change()
        .set(Post::title, "  changed ")
        .update(db)
        .await;
    let log = take_log();
    let title = r.as_ref().map(|p| p.title.clone()).ok();
    json!({"log": log, "ok": r.is_ok(), "title": title, "stored": Post::find(p.id, db).await.unwrap().title})
}

/// O08 destroy.
async fn o08(db: &Db) -> Value {
    let p = make(db, "eight").await;
    let r = p.destroy(db).await;
    json!({"log": take_log(), "ok": r.is_ok()})
}
