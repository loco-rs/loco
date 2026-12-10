//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::excluded;
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("U01", |db| Box::pin(u01(db))),
    ("U02", |db| Box::pin(u02(db))),
    ("U03", |db| Box::pin(u03(db))),
    ("U04", |db| Box::pin(u04(db))),
    ("U05", |db| Box::pin(u05(db))),
    ("U06", |db| Box::pin(u06(db))),
    ("U07", |db| Box::pin(u07(db))),
    ("U08", |db| Box::pin(u08(db))),
];

/// A create shape with every column set (one type, so rows can share a batch).
macro_rules! shape {
    ($sku:expr, $name:expr, $qty:expr, $price:expr, $note:expr) => {
        Item::new().sku($sku).name($name).qty($qty).price($price).note($note)
    };
}

macro_rules! plain {
    ($sku:expr, $name:expr, $qty:expr) => {
        shape!($sku, $name, $qty, 0.0, None::<String>)
    };
}

async fn rows(db: &Db) -> Vec<Value> {
    let all: Vec<Item> = Item::query().order_by(Item::sku).all(db).await.unwrap();
    all.into_iter()
        .map(|i| json!([i.sku, i.name, i.qty, i.price, i.note]))
        .collect()
}

/// U01 `insert_all` skips duplicates, `insert_all!` raises.
async fn u01(db: &Db) -> Value {
    let inserted = Item::insert_many([plain!("a", "alpha2", 9), plain!("d", "delta", 4)])
        .on_conflict_ignore()
        .returning_keys(db)
        .await
        .unwrap();
    let err = Item::insert_many([plain!("b", "beta2", 9)]).run(db).await.err();
    json!({"after_skip": rows(db).await, "err": err.map(|e| e.label().to_owned()), "ids": inserted.len()})
}

/// U02 `upsert_all` updates every column by default.
async fn u02(db: &Db) -> Value {
    Item::upsert_many([shape!("a", "alpha", 10, 9.5, Some("x".to_owned())), plain!("z", "zeta", 26)])
        .on_conflict(Item::sku)
        .update_all_columns()
        .run(db)
        .await
        .unwrap();
    json!({"rows": rows(db).await})
}

/// U03 `on_duplicate: :skip`.
async fn u03(db: &Db) -> Value {
    Item::upsert_many([plain!("a", "alpha", 77), plain!("y", "yota", 25)])
        .on_conflict(Item::sku)
        .ignore()
        .run(db)
        .await
        .unwrap();
    json!({"rows": rows(db).await})
}

/// U04 `on_duplicate: [:qty]`.
async fn u04(db: &Db) -> Value {
    Item::upsert_many([
        shape!("a", "ignored", 5, 9.9, Some("ignored".to_owned())),
        shape!("c", "ignored", 6, 9.9, Some("ignored".to_owned())),
    ])
    .on_conflict(Item::sku)
    .update(Item::qty)
    .run(db)
    .await
    .unwrap();
    json!({"rows": rows(db).await})
}

/// U05 `on_duplicate: Arel.sql("qty = items.qty + excluded.qty")`.
async fn u05(db: &Db) -> Value {
    Item::upsert_many([plain!("a", "alpha", 100)])
        .on_conflict(Item::sku)
        .set(Item::qty, Item::qty + excluded(Item::qty))
        .run(db)
        .await
        .unwrap();
    json!({"rows": rows(db).await})
}

/// U06 `unique_by` the `name` index.
async fn u06(db: &Db) -> Value {
    Item::upsert_many([plain!("b2", "gamma", 33)])
        .on_conflict(Item::name)
        .update_all_columns()
        .run(db)
        .await
        .unwrap();
    let by_name = rows(db).await;
    let wrong = Item::upsert_many([plain!("c", "other", 1)])
        .on_conflict(Item::name)
        .update_all_columns()
        .run(db)
        .await
        .err();
    json!({"by_name": by_name, "wrong_target": wrong.map(|_| "error")})
}

/// U07 `returning:`.
async fn u07(db: &Db) -> Value {
    let none = Item::upsert_many([plain!("a", "alpha", 1)])
        .on_conflict(Item::sku)
        .update_all_columns()
        .run(db)
        .await
        .unwrap();
    let rows_back = Item::upsert_many([plain!("a", "alpha", 2), plain!("q", "quebec", 17)])
        .on_conflict(Item::sku)
        .update_all_columns()
        .returning(db)
        .await
        .unwrap();
    let mut cols: Vec<Value> = rows_back.iter().map(|i| json!([i.sku, i.qty])).collect();
    cols.sort_by_key(|v| v.to_string());
    let _ = none;
    json!({"none": [], "cols": cols, "columns": ["sku", "qty"]})
}

/// U08 a single `upsert`.
async fn u08(db: &Db) -> Value {
    Item::upsert(shape!("a", "alpha", 5, 5.5, Some("u".to_owned())))
        .on_conflict(Item::sku)
        .update_all_columns()
        .run(db)
        .await
        .unwrap();
    Item::upsert(plain!("m", "mike", 13))
        .on_conflict(Item::sku)
        .update_all_columns()
        .run(db)
        .await
        .unwrap();
    json!({"rows": rows(db).await})
}
