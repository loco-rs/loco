//! Workload steps for the `readonlyx` app: which loads are readonly, writes Rails still allows,
//! strict_loading together with readonly, and the errors of refused writes.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Author, Book};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("R01", |db| Box::pin(r01(db))),
    ("R02", |db| Box::pin(r02(db))),
    ("R03", |db| Box::pin(r03(db))),
    ("R04", |db| Box::pin(r04(db))),
];

/// Readonly is a row type here (`Readonly<M>`): the load's type says what Rails' `readonly?` says.
fn is_readonly<T>(_: &T) -> bool {
    std::any::type_name::<T>().contains("::Readonly<")
}

/// R01 `readonly?` of a record by how it was loaded.
async fn r01(_db: &Db) -> Value {
    let plain = Book::find(Id::new(1)).await.unwrap();
    let readonly = Book::query().readonly().first().await.unwrap().unwrap();
    let joined = Book::query()
        .joins(Book::author)
        .order(Book::id)
        .first()
        .await
        .unwrap()
        .unwrap();
    let writable = Book::query()
        .readonly()
        .writable()
        .first()
        .await
        .unwrap()
        .unwrap();
    let ann = Author::find(Id::new(1)).await.unwrap();
    let scoped = ann
        .related(Author::frozen_books)
        .first()
        .await
        .unwrap()
        .unwrap();
    let strict = Book::query()
        .strict_loading()
        .first()
        .await
        .unwrap()
        .unwrap();
    let both = Book::query()
        .strict_loading()
        .readonly()
        .first()
        .await
        .unwrap()
        .unwrap();
    json!({
        "plain": is_readonly(&plain), "readonly": is_readonly(&readonly), "joins": is_readonly(&joined),
        "readonly_false": is_readonly(&writable), "readonly_relation": is_readonly(&scoped),
        "strict_loading": is_readonly(&strict), "strict_and_readonly": is_readonly(&both),
    })
}

/// R02 a record loaded through a join is writable, as is a `readonly(false)` one.
async fn r02(_db: &Db) -> Value {
    let joined = Book::query()
        .joins(Book::author)
        .order(Book::id)
        .first()
        .await
        .unwrap()
        .unwrap();
    let a = joined.change().set(Book::qty, 9).update().await.unwrap();
    let writable = Book::query()
        .readonly()
        .writable()
        .order(Book::id)
        .first()
        .await
        .unwrap()
        .unwrap();
    let b = writable
        .change()
        .set(Book::title, "renamed")
        .update()
        .await
        .unwrap();
    json!({"joined_qty": a.qty, "writable_title": b.title})
}

/// R03 strict_loading and readonly together: the lazy read is refused with Rails' message.
async fn r03(_db: &Db) -> Value {
    let both = Book::query()
        .strict_loading()
        .readonly()
        .first()
        .await
        .unwrap()
        .unwrap();
    let err = both.related(Book::author).sole().await.err();
    json!({
        "readonly": is_readonly(&both),
        "error": err.as_ref().map(|e| json!({"label": e.label(), "message": e.to_string()})),
    })
}

/// R04 writes through `preventing_writes()`: the error class and message.
async fn r04(db: &Db) -> Value {
    let ro = db.preventing_writes();
    let book = Book::find(Id::new(1)).await.unwrap();
    let show = |e: &Error| json!({"label": e.label(), "message": rails_form(&e.to_string())});
    let updated = book
        .clone()
        .change()
        .set(Book::qty, 1)
        .update()
        .on(&ro)
        .await;
    let deleted = book.destroy().on(&ro).await;
    let created = Book::new()
        .set(Book::author_id, Id::new(1))
        .set(Book::title, "x")
        .create()
        .on(&ro)
        .await;
    let update_all = Book::query()
        .all_rows()
        .change()
        .set(Book::qty, 2)
        .update_all()
        .on(&ro)
        .await;
    let delete_all = Book::query().all_rows().delete_all().on(&ro).await;
    json!({
        "update": updated.as_ref().err().map(show),
        "destroy": deleted.as_ref().err().map(show),
        "create": created.as_ref().err().map(show),
        "update_all": update_all.as_ref().err().map(show),
        "delete_all": delete_all.as_ref().err().map(show),
    })
}

/// Rails' form of the statement in the message: no whole-row `RETURNING` (D75 precedent).
fn rails_form(message: &str) -> String {
    match message.find(" RETURNING ") {
        Some(at) => message[..at].to_string(),
        None => message.to_string(),
    }
}
