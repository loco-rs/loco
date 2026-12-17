//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use loco_orm::upsert::excluded;
use serde_json::{json, Value};

use crate::schema::Part;

/// Unused: every step runs on both dialects. `main` records the dialect here.
pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("X01", |db| Box::pin(x01(db))),
    ("X02", |db| Box::pin(x02(db))),
    ("X03", |db| Box::pin(x03(db))),
    ("X04", |db| Box::pin(x04(db))),
    ("X05", |db| Box::pin(x05(db))),
    ("X06", |db| Box::pin(x06(db))),
    ("X07", |db| Box::pin(x07(db))),
];

macro_rules! part {
    ($sku:expr, $code:expr, $name:expr, $qty:expr, $price:expr) => {
        Part::new()
            .set(Part::sku, $sku)
            .set(Part::code, $code)
            .set(Part::name, $name)
            .set(Part::qty, $qty)
            .set(Part::price, $price)
    };
}

async fn rows(db: &Db) -> Value {
    let all = Part::query().order(Part::id.asc()).all(db).await.unwrap();
    json!(all
        .iter()
        .map(|p| json!([p.id.into_inner(), p.sku, p.code, p.name, p.qty, p.price]))
        .collect::<Vec<_>>())
}

/// X01 `insert_all`: a duplicate sku is skipped.
async fn x01(db: &Db) -> Value {
    let n = Part::insert_all([
        part!("p1", "c9", "dupe", 1, 1),
        part!("p4", "c4", "new4", 4, 40),
    ])
    .on_conflict_ignore()
    .run(db)
    .await
    .unwrap();
    json!({"inserted": n, "rows": rows(db).await})
}

/// X02 `upsert_all` updates every non-key column of a conflicting row.
async fn x02(db: &Db) -> Value {
    Part::upsert_all([
        part!("p2", "c2", "gadget2", 21, 210),
        part!("p5", "c5", "new5", 5, 50),
    ])
    .on_conflict(Part::sku)
    .update_all_columns()
    .run(db)
    .await
    .unwrap();
    rows(db).await
}

/// X03 `update_only: [:qty]`.
async fn x03(db: &Db) -> Value {
    Part::upsert_all([
        part!("p1", "c1", "changed", 99, 999),
        part!("p6", "c6", "new6", 6, 60),
    ])
    .on_conflict(Part::sku)
    .update((Part::qty,))
    .run(db)
    .await
    .unwrap();
    rows(db).await
}

/// X04 a conflict on the other unique index.
async fn x04(db: &Db) -> Value {
    Part::upsert_all([part!("zz", "c3", "viacode", 33, 330)])
        .on_conflict(Part::code)
        .update_all_columns()
        .run(db)
        .await
        .unwrap();
    rows(db).await
}

/// X05 `returning`: the written rows' ids and skus; and no returning.
async fn x05(db: &Db) -> Value {
    let back = Part::upsert_all([
        part!("p2", "c2", "gadget2", 22, 210),
        part!("p7", "c7", "new7", 7, 70),
    ])
    .on_conflict(Part::sku)
    .update_all_columns()
    .returning(db)
    .await
    .unwrap();
    let mut ids: Vec<Value> = back
        .iter()
        .map(|p| json!([p.id.into_inner(), p.sku]))
        .collect();
    ids.sort_by_key(ToString::to_string);
    let none = Part::upsert_all([part!("p8", "c8", "new8", 8, 80)])
        .on_conflict(Part::sku)
        .update_all_columns()
        .run(db)
        .await
        .is_ok();
    json!({"returning": ids, "no_returning_ok": none})
}

/// X06 an expression of the stored and the proposed row.
async fn x06(db: &Db) -> Value {
    Part::upsert_all([part!("p1", "c1", "x", 5, 0), part!("p3", "zz", "x", 7, 0)])
        .on_conflict(Part::sku)
        .set(Part::qty, Part::qty + excluded(Part::qty))
        .run(db)
        .await
        .unwrap();
    rows(db).await
}

/// X07 the final rows.
async fn x07(db: &Db) -> Value {
    rows(db).await
}
