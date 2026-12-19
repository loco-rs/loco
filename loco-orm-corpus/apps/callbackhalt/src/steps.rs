//! Workload steps. Each returns `{"log": [..callbacks in order..], ..}` (the SPEC defines the rest).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_log, Note};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "H01" => h01, "H02" => h02, "H03" => h03, "H04" => h04, "H05" => h05, "H06" => h06,
    "H07" => h07, "H08" => h08, "H09" => h09, "H10" => h10, "H11" => h11, "H12" => h12,
}

/// What a failed write is, as Rails names it: `RecordNotSaved`, `RecordNotDestroyed`, `RecordInvalid`.
fn failure(e: &Error) -> Value {
    let kind = match e {
        Error::Aborted { operation, .. } if *operation == Op::Delete => "not_destroyed",
        Error::Aborted { .. } => "not_saved",
        Error::NotDestroyed { .. } => "not_destroyed",
        Error::Validation(_) => "invalid",
        other => other.label(),
    };
    json!({"kind": kind, "message": e.to_string()})
}

fn outcome<T>(r: &Result<T>) -> Value {
    match r {
        Ok(_) => Value::Null,
        Err(e) => failure(e),
    }
}

async fn titles(_db: &Db) -> Vec<String> {
    Note::query()
        .order(Note::id)
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|p| p.title)
        .collect()
}

async fn note(_db: &Db, title: &str) -> Note {
    Note::filter(Note::title.eq(title))
        .first()
        .await
        .unwrap()
        .unwrap()
}

/// A fresh note without its callbacks noise: written, then the log cleared.
async fn make(_db: &Db, title: &str) -> Note {
    let n = Note::new()
        .set(Note::title, title)
        .set(Note::hits, 0)
        .create()
        .await
        .unwrap();
    take_log();
    n
}

fn id_of(n: &Note) -> i64 {
    *n.id.get()
}

/// H01 `create` halted by the second `before_save`: `false`, the third never runs, nothing stored.
async fn h01(db: &Db) -> Value {
    take_log();
    let r = Note::new()
        .set(Note::title, "halt:before_save_2")
        .set(Note::hits, 0)
        .create()
        .await;
    json!({"log": take_log(), "failed": r.is_err(),
           "stored": titles(db).await.iter().any(|t| t.starts_with("halt:"))})
}

/// H02 `create!` halted by `before_create`: `RecordNotSaved`, "Failed to save the record".
async fn h02(_db: &Db) -> Value {
    take_log();
    let r = Note::new()
        .set(Note::title, "halt:before_create")
        .set(Note::hits, 0)
        .create()
        .await;
    json!({"log": take_log(), "error": outcome(&r)})
}

/// H03 `update` / `update!` halted by `before_update`: the row keeps its title.
async fn h03(db: &Db) -> Value {
    let n = make(db, "three").await;
    let plain = n
        .clone()
        .change()
        .set(Note::title, "halt:before_update")
        .update()
        .await;
    let first = take_log();
    let r = n
        .change()
        .set(Note::title, "halt:before_update")
        .update()
        .await;
    json!({"log": [first, take_log()], "failed": plain.is_err(), "error": outcome(&r),
           "title": note(db, "three").await.title})
}

/// H04 `destroy` / `destroy!` halted by the second `before_destroy`: the row stays, no around, no after.
async fn h04(db: &Db) -> Value {
    let n = make(db, "halt:before_destroy_2").await;
    let id = id_of(&n);
    let r = n.destroy().await;
    json!({"log": take_log(), "error": outcome(&r), "id": id,
           "stored": titles(db).await.iter().filter(|t| *t == "halt:before_destroy_2").count()})
}

/// H05 `throw(:abort)` in `before_validation`: `save` is `false`, `save!` is `RecordNotSaved`.
async fn h05(_db: &Db) -> Value {
    take_log();
    let r = Note::new()
        .set(Note::title, "halt:before_validation")
        .set(Note::hits, 0)
        .create()
        .await;
    json!({"log": take_log(), "error": outcome(&r)})
}

/// H06 the halting order: a halt in the first `before_save` stops the later ones, and a halt in
/// `before_create` runs every `before_save` first.
async fn h06(_db: &Db) -> Value {
    take_log();
    let a = Note::new()
        .set(Note::title, "halt:before_save_1")
        .set(Note::hits, 0)
        .create()
        .await;
    let first = take_log();
    let b = Note::new()
        .set(Note::title, "halt:before_create")
        .set(Note::hits, 0)
        .create()
        .await;
    json!({"before_save_1": first, "before_create": take_log(),
           "failed": [a.is_err(), b.is_err()]})
}

/// H07 `prepend: true`: the callbacks written last run first (create).
async fn h07(_db: &Db) -> Value {
    take_log();
    let r = Note::new()
        .set(Note::title, "seven")
        .set(Note::hits, 0)
        .create()
        .await;
    json!({"log": take_log(), "ok": r.is_ok()})
}

/// H08 `prepend: true` on update and destroy; an `after_save` with `prepend: true` keeps its place.
async fn h08(db: &Db) -> Value {
    let n = make(db, "eight").await;
    let n = n
        .change()
        .set(Note::title, "eight b")
        .update()
        .await
        .unwrap();
    let u = take_log();
    n.destroy().await.unwrap();
    json!({"update": u, "destroy": take_log()})
}

/// H09 `update_columns` / `update_column`: no callbacks, no validation, no `updated_at`.
async fn h09(db: &Db) -> Value {
    take_log();
    let n = Note::filter(Note::title.eq("alpha"))
        .first()
        .await
        .unwrap()
        .unwrap();
    let count = Note::filter(Note::id.eq(n.id))
        .change()
        .set(Note::hits, 5)
        .set(Note::title, "alpha b")
        .no_touch()
        .update_all()
        .await
        .unwrap();
    let after = note(db, "alpha b").await;
    json!({"log": take_log(), "count": count, "hits": after.hits,
           "updated_at": after.updated_at.format("%Y-%m-%d").to_string()})
}

/// H10 `update_columns` writes a title the callbacks would halt on: nothing runs, the row is written.
async fn h10(db: &Db) -> Value {
    let n = Note::filter(Note::title.eq("beta"))
        .first()
        .await
        .unwrap()
        .unwrap();
    Note::filter(Note::id.eq(n.id))
        .change()
        .set(Note::title, "halt:before_save_1")
        .no_touch()
        .update_all()
        .await
        .unwrap();
    json!({"log": take_log(), "title": note(db, "halt:before_save_1").await.title})
}

/// H11 an exception in `after_save` unwinds through both `around_save` callbacks: no after halves.
async fn h11(db: &Db) -> Value {
    take_log();
    let r = Note::new()
        .set(Note::title, "raise")
        .set(Note::hits, 0)
        .create()
        .await;
    json!({"log": take_log(), "failed": r.is_err(),
           "stored": titles(db).await.iter().any(|t| t == "raise")})
}

/// H12 a halted `create` inside an outer transaction is `false` and does not roll the outer one back.
async fn h12(db: &Db) -> Value {
    take_log();
    let tx = db.begin().await.unwrap();
    let a = Note::new()
        .set(Note::title, "twelve-a")
        .set(Note::hits, 0)
        .create()
        .on(&tx)
        .await;
    let b = Note::new()
        .set(Note::title, "halt:before_save_1")
        .set(Note::hits, 0)
        .create()
        .on(&tx)
        .await;
    let c = Note::new()
        .set(Note::title, "twelve-c")
        .set(Note::hits, 0)
        .create()
        .on(&tx)
        .await;
    tx.commit().await.unwrap();
    json!({"log": take_log(), "ok": [a.is_ok(), b.is_ok(), c.is_ok()],
           "stored": titles(db).await.iter().filter(|t| t.starts_with("twelve")).count()})
}
