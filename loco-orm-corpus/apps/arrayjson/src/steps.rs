//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::JsonPath;
use loco_orm::prelude::*;
use loco_orm::sql::json_text;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("A01", |db| Box::pin(a01(db))),
    ("A02", |db| Box::pin(a02(db))),
    ("A03", |db| Box::pin(a03(db))),
    ("A04", |db| Box::pin(a04(db))),
    ("A05", |db| Box::pin(a05(db))),
    ("A06", |db| Box::pin(a06(db))),
];

fn ids(rows: Vec<Id<Doc>>) -> Vec<i64> {
    rows.into_iter().map(|i| i64::from(*i.get())).collect()
}

/// A01 `kind = 'pro'`.
async fn a01(db: &Db) -> Value {
    let rows: Vec<Id<Doc>> = Doc::query()
        .filter(json_text(Doc::meta, "kind").eq("pro"))
        .order(Doc::id)
        .select(Doc::id)
        .all(db)
        .await
        .unwrap();
    json!({"ids": ids(rows)})
}

/// A02 NULL is never equal.
async fn a02(db: &Db) -> Value {
    let ne: Vec<Id<Doc>> = Doc::query()
        .filter(json_text(Doc::meta, "kind").ne("pro"))
        .order(Doc::id)
        .select(Doc::id)
        .all(db)
        .await
        .unwrap();
    json!({"not_pro": ids(ne)})
}

/// A03 order by the text of a key.
async fn a03(db: &Db) -> Value {
    let rows: Vec<Id<Doc>> = Doc::query()
        .order((json_text(Doc::meta, "rank").asc(), Doc::id.asc()))
        .select(Doc::id)
        .all(db)
        .await
        .unwrap();
    json!({"by_rank": ids(rows)})
}

/// A04 a key with a dot is one key.
async fn a04(db: &Db) -> Value {
    let rows: Vec<Id<Doc>> = Doc::query()
        .filter(json_text(Doc::meta, "a.b").eq("dot"))
        .order(Doc::id)
        .select(Doc::id)
        .all(db)
        .await
        .unwrap();
    json!({"dot": ids(rows)})
}

/// A05 `kind IS NULL`.
async fn a05(db: &Db) -> Value {
    let rows: Vec<Id<Doc>> = Doc::query()
        .filter(json_text(Doc::meta, "kind").is_null())
        .order(Doc::id)
        .select(Doc::id)
        .all(db)
        .await
        .unwrap();
    json!({"null_kind": ids(rows)})
}

/// A06 scalars out of a json column: a number written `1e2` and a duplicate key.
async fn a06(db: &Db) -> Value {
    let number: Vec<Option<f64>> = Doc::filter(Doc::meta.number_at(&["n"]).is_not_null())
        .select(Doc::meta.number_at(&["n"]))
        .all(db)
        .await
        .unwrap();
    let dup: Vec<Option<String>> = Doc::filter(Doc::meta.text_at(&["dup"]).is_not_null())
        .select(Doc::meta.text_at(&["dup"]))
        .all(db)
        .await
        .unwrap();
    json!({"number": number.first().copied().flatten(), "dup": dup.into_iter().next().flatten()})
}
