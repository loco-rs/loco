//! Workload steps for the `finders` app: `find` with ids, `find_by!`/`take!`/`first!`/`last!`, `sole`,
//! `first(n)`/`last(n)` and `find` on a limited relation, with the error labels and messages.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Book, Shelf};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("F01", |db| Box::pin(f01(db))),
    ("F02", |db| Box::pin(f02(db))),
    ("F03", |db| Box::pin(f03(db))),
    ("F04", |db| Box::pin(f04(db))),
    ("F05", |db| Box::pin(f05(db))),
    ("F06", |db| Box::pin(f06(db))),
];

/// `{"ok": value}` or `{"error": label, "message": text}`.
fn out<T: serde::Serialize>(r: Result<T>) -> Value {
    match r {
        Ok(v) => json!({"ok": v}),
        Err(e) => json!({"error": label(&e), "message": e.to_string()}),
    }
}

fn label(e: &Error) -> &'static str {
    match e {
        Error::NotFound { .. } => "not_found",
        Error::MultipleRows { .. } => "sole_record_exceeded",
        other => other.label(),
    }
}

fn ids(rows: &[Book]) -> Vec<i64> {
    rows.iter().map(|b| b.id.into_inner()).collect()
}

fn id_of(b: Book) -> i64 {
    b.id.into_inner()
}

async fn many(db: &Db, wanted: &[i64]) -> Result<Vec<i64>> {
    Book::find_many(wanted.iter().map(|i| Id::<Book>::new(*i)), db)
        .await
        .map(|r| ids(&r))
}

/// F01 `find` with an array of ids: the order asked for, duplicates once, the message of a missing one.
async fn f01(db: &Db) -> Value {
    json!({
        "reordered": out(many(db, &[3, 1, 2]).await),
        "duplicates": out(many(db, &[1, 1, 2]).await),
        "empty": out(many(db, &[]).await),
        "single_array": out(many(db, &[4]).await),
        "missing_some": out(many(db, &[1, 99, 2]).await),
        "missing_all": out(many(db, &[98, 99]).await),
        "splat": out(many(db, &[5, 4]).await),
    })
}

/// F02 `find` with one id, on a relation.
async fn f02(db: &Db) -> Value {
    json!({
        "one": out(Book::find(Id::new(2), db).await.map(id_of)),
        "missing": out(Book::find(Id::new(99), db).await.map(id_of)),
        "relation": out(Book::filter(Book::pages.between(10, 30)).find(Id::new(4), db).await.map(id_of)),
        "relation_miss": out(Book::filter(Book::pages.between(10, 30)).find(Id::new(1), db).await.map(id_of)),
    })
}

/// F03 the bang finders.
async fn f03(db: &Db) -> Value {
    json!({
        "find_by": out(Book::filter(Book::title.eq("alpha")).take_required(db).await.map(id_of)),
        "find_by_miss": out(Book::filter(Book::title.eq("none")).take_required(db).await.map(id_of)),
        "take": out(Book::filter(Book::title.eq("none")).take_required(db).await.map(id_of)),
        "first": out(Shelf::query().first_required(db).await.map(|s| s.id.into_inner())),
        "last": out(Shelf::query().last_required(db).await.map(|s| s.id.into_inner())),
        "first_where": out(Book::filter(Book::pages.eq(999)).first_required(db).await.map(id_of)),
        "last_where": out(Book::filter(Book::pages.eq(999)).last_required(db).await.map(id_of)),
        "take_ok": out(Book::query().order_by(Book::id).take_required(db).await.map(id_of)),
        "first_ok": out(Book::query().first_required(db).await.map(id_of)),
        "last_ok": out(Book::query().last_required(db).await.map(id_of)),
    })
}

/// F04 `sole` and `find_sole_by`.
async fn f04(db: &Db) -> Value {
    let sole = |title: &'static str| async move {
        Book::filter(Book::title.eq(title))
            .sole(db)
            .await
            .map(id_of)
    };
    json!({
        "sole": out(sole("charlie").await),
        "none": out(sole("none").await),
        "many": out(sole("alpha").await),
        "find_sole_by": out(Book::query().find_sole_by(Book::title.eq("delta"), db).await.map(id_of)),
        "find_sole_by_none": out(Book::query().find_sole_by(Book::title.eq("none"), db).await.map(id_of)),
        "find_sole_by_many": out(Book::query().find_sole_by(Book::title.eq("alpha"), db).await.map(id_of)),
    })
}

/// F05 `first(n)` / `last(n)`, with and without an order.
async fn f05(db: &Db) -> Value {
    json!({
        "first2": ids(&Book::query().first_n(2, db).await.unwrap()),
        "last2": ids(&Book::query().last_n(2, db).await.unwrap()),
        "first_ordered": ids(&Book::query().order_by(Book::title).first_n(2, db).await.unwrap()),
        "last_ordered": ids(&Book::query().order_by(Book::pages).last_n(2, db).await.unwrap()),
        "last_title_pages": ids(&Book::query().order_by(Book::title).order_by(Book::pages).last_n(3, db).await.unwrap()),
        "first0": ids(&Book::query().first_n(0, db).await.unwrap()),
        "first_many": ids(&Book::query().first_n(99, db).await.unwrap()),
        "last_many": ids(&Book::query().last_n(99, db).await.unwrap()),
        "limited_first": ids(&Book::query().limit(3).first_n(2, db).await.unwrap()),
        "limited_last": ids(&Book::query().limit(3).last_n(2, db).await.unwrap()),
        "where_first": ids(&Book::filter(Book::pages.gt(15)).first_n(2, db).await.unwrap()),
        "where_last": ids(&Book::filter(Book::pages.gt(15)).last_n(2, db).await.unwrap()),
    })
}

/// F06 `find` on a relation with `limit`, `offset` and an order.
async fn f06(db: &Db) -> Value {
    json!({
        "limit_find": out(Book::query().limit(2).find(Id::new(4), db).await.map(id_of)),
        "limit_find_array": out(Book::query().limit(2).find_many([1, 2, 3].map(Id::new), db).await.map(|r| ids(&r))),
        "limit_find_some": out(Book::query().limit(5).find_many([1, 2].map(Id::new), db).await.map(|r| ids(&r))),
        "offset_find": out(Book::query().offset(1).find(Id::new(1), db).await.map(id_of)),
        "order_find": out(Book::query().order_by(Book::pages.desc()).find(Id::new(3), db).await.map(id_of)),
    })
}
