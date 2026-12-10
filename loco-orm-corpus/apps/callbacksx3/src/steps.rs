//! Workload steps. Each returns `{"log": [..callbacks in order..], ..}` (the SPEC defines the rest).

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{take_log, Author, Book, Owner, Parcel, Publisher, Task};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "X01" => x01, "X02" => x02, "X03" => x03, "X04" => x04, "X05" => x05,
    "X06" => x06, "X07" => x07, "X08" => x08, "X09" => x09, "X10" => x10,
}

/// What a failed write is, as Rails names it.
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

async fn task_titles(db: &Db) -> Vec<String> {
    Task::query()
        .order_by(Task::id)
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect()
}

/// A task without the log noise.
async fn make_task(db: &Db, title: &str) -> Task {
    let t = Task::new().title(title).create(db).await.unwrap();
    take_log();
    t
}

/// X01 `around_save` that does not yield, the outer one: nothing after it runs, nothing is stored.
async fn x01(db: &Db) -> Value {
    take_log();
    let r = Task::new().title("halt:around_save_1").create(db).await;
    json!({"log": take_log(), "error": outcome(&r), "stored": task_titles(db).await})
}

/// X02 the inner `around_save` does not yield: the outer one's after half still runs, nothing is stored.
async fn x02(db: &Db) -> Value {
    take_log();
    let r = Task::new().title("halt:around_save_2").create(db).await;
    json!({"log": take_log(), "error": outcome(&r), "stored": task_titles(db).await})
}

/// X03 `around_create` that does not yield: the `around_save` halves close around it, no `after_save`.
async fn x03(db: &Db) -> Value {
    take_log();
    let r = Task::new().title("halt:around_create").create(db).await;
    json!({"log": take_log(), "error": outcome(&r), "stored": task_titles(db).await})
}

/// X04 `around_update` that does not yield: the row keeps its title.
async fn x04(db: &Db) -> Value {
    let t = make_task(db, "four").await;
    let r = t.change().title("halt:around_update").update(db).await;
    json!({"log": take_log(), "error": outcome(&r), "stored": task_titles(db).await})
}

/// X05 `around_destroy` that does not yield: `before_destroy` ran, the row stays, `RecordNotDestroyed`.
async fn x05(db: &Db) -> Value {
    let t = make_task(db, "halt:around_destroy").await;
    let r = t.delete(db).await;
    json!({"log": take_log(), "error": outcome(&r), "stored": task_titles(db).await})
}

async fn stamps(db: &Db) -> Value {
    let publisher = Publisher::find(1, db).await.unwrap();
    let authors = Author::query().order_by(Author::id).all(db).await.unwrap();
    let books = Book::query().order_by(Book::id).all(db).await.unwrap();
    json!({
        "publisher": publisher.updated_at.to_string(),
        "authors": authors.iter().map(|a| a.updated_at.to_string()).collect::<Vec<_>>(),
        "books": books.iter().map(|b| (b.title.clone(), b.updated_at.to_string(), b.seen_at.map(|t| t.to_string()))).collect::<Vec<_>>(),
    })
}

/// X06 `touch` on the seeded book: `after_touch` of the book, the author and the publisher, and each `updated_at`.
async fn x06(db: &Db) -> Value {
    take_log();
    let book = Book::find(1, db).await.unwrap();
    take_log();
    book.touch(db).await.unwrap();
    json!({"log": take_log(), "stamps": stamps(db).await})
}

/// X07 create, update (changed, unchanged) and destroy of a book each touch the author, and through it the publisher.
async fn x07(db: &Db) -> Value {
    take_log();
    let book = Book::new()
        .author_id(Id::from(1))
        .title("second")
        .create(db)
        .await
        .unwrap();
    let created = take_log();
    let changed = book
        .clone()
        .change()
        .title("second b")
        .update(db)
        .await
        .unwrap();
    let updated = take_log();
    let _ = changed
        .clone()
        .change()
        .title("second b")
        .update(db)
        .await
        .unwrap();
    let unchanged = take_log();
    changed.delete(db).await.unwrap();
    let destroyed = take_log();
    json!({"created": created, "updated": updated, "unchanged": unchanged, "destroyed": destroyed,
           "stamps": stamps(db).await})
}

/// X08 `touch(:seen_at)` and `touch(time: ..)`: the named column and `updated_at`, the owners are touched too.
async fn x08(db: &Db) -> Value {
    let book = Book::find(1, db).await.unwrap();
    take_log();
    let later = chrono::DateTime::from_timestamp(1_772_366_400 + 3600, 0).unwrap();
    book.touch_columns_at(Book::seen_at, later, db)
        .await
        .unwrap();
    json!({"log": take_log(), "stamps": stamps(db).await})
}

async fn counts(db: &Db) -> Value {
    json!({
        "authors": Author::query().count(db).await.unwrap(),
        "books": Book::query().count(db).await.unwrap(),
        "owners": Owner::query().count(db).await.unwrap(),
        "parcels": Parcel::query().count(db).await.unwrap(),
    })
}

/// X09 a `before_destroy` declared before the dependents halts: no book is destroyed, and one that does not halt
/// destroys its books after the hook.
async fn x09(db: &Db) -> Value {
    let guard = Author::new().name("guard").create(db).await.unwrap();
    Book::new()
        .author_id(guard.id)
        .title("g1")
        .create(db)
        .await
        .unwrap();
    take_log();
    let r = guard.delete(db).await;
    let halted = take_log();
    let plain = Author::new().name("plain").create(db).await.unwrap();
    Book::new()
        .author_id(plain.id)
        .title("p1")
        .create(db)
        .await
        .unwrap();
    Book::new()
        .author_id(plain.id)
        .title("p2")
        .create(db)
        .await
        .unwrap();
    take_log();
    let r2 = plain.delete(db).await;
    json!({"halted": halted, "error": outcome(&r), "ok": take_log(), "error_ok": outcome(&r2), "counts": counts(db).await})
}

/// X10 a `before_destroy` declared after the dependents halts: the parcels were destroyed first, and the
/// transaction rolls them back.
async fn x10(db: &Db) -> Value {
    let guard = Owner::new().name("guard").create(db).await.unwrap();
    Parcel::new()
        .owner_id(guard.id)
        .label("a")
        .create(db)
        .await
        .unwrap();
    Parcel::new()
        .owner_id(guard.id)
        .label("b")
        .create(db)
        .await
        .unwrap();
    take_log();
    let r = guard.delete(db).await;
    json!({"log": take_log(), "error": outcome(&r), "counts": counts(db).await})
}
