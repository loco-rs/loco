//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::expr::upper;
use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Category, Item};

/// Unused: every step runs on both dialects. `main` records the dialect here.
pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("K01", |db| Box::pin(k01(db))),
    ("K02", |db| Box::pin(k02(db))),
    ("K03", |db| Box::pin(k03(db))),
    ("K04", |db| Box::pin(k04(db))),
    ("K05", |db| Box::pin(k05(db))),
    ("K06", |db| Box::pin(k06(db))),
    ("K07", |db| Box::pin(k07(db))),
    ("K08", |db| Box::pin(k08(db))),
];

fn dec(d: Decimal) -> f64 {
    d.to_string().parse().unwrap()
}

fn ids(v: Vec<Id<Item>>) -> Vec<i64> {
    v.into_iter().map(Id::into_inner).collect()
}

/// K01 several columns, mixed types and a NULL.
async fn k01(db: &Db) -> Value {
    let rows: Vec<(String, Option<i32>, bool)> = Item::query()
        .order_by(Item::id.asc())
        .select((Item::name, Item::qty, Item::active))
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// K02 typecast of plucked values.
async fn k02(db: &Db) -> Value {
    let rows: Vec<(f64, f64, String, Option<String>, bool)> = Item::query()
        .order_by(Item::id.asc())
        .limit(5)
        .select((
            Item::price,
            Item::weight,
            Item::made_on,
            Item::stocked_at,
            Item::active,
        ))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(
            |(p, w, d, t, a): (Decimal, f64, Date, Option<Timestamp>, bool)| {
                (
                    dec(p),
                    w,
                    d.to_string(),
                    t.map(|t| t.format("%Y-%m-%d %H:%M:%S").to_string()),
                    a,
                )
            },
        )
        .collect();
    json!(rows)
}

/// K03 SQL fragments: arithmetic, a function, a grouped aggregate.
async fn k03(db: &Db) -> Value {
    let doubled: Vec<i32> = Item::query()
        .order_by(Item::id.asc())
        .limit(4)
        .select(Item::level * 2)
        .all(db)
        .await
        .unwrap();
    let shout: Vec<(String, i32)> = Item::query()
        .order_by(Item::id.asc())
        .limit(3)
        .select((upper(Item::name), Item::level * 10))
        .all(db)
        .await
        .unwrap();
    let grouped: Vec<(String, i64)> = Item::query()
        .group_by(Item::kind)
        .select((Item::kind, count()))
        .order_by(Item::kind.asc())
        .all(db)
        .await
        .unwrap();
    json!({"doubled": doubled, "shout": shout, "grouped": grouped})
}

/// K04 across a join.
async fn k04(db: &Db) -> Value {
    let qualified: Vec<(String, String)> = Item::query()
        .join(Item::category)
        .filter(Item::active.eq(true))
        .order_by(Item::id.asc())
        .select((Category::name, Item::name))
        .all(db)
        .await
        .unwrap();
    let plain: Vec<String> = Item::query()
        .join(Item::category)
        .filter(Category::name.eq("toys"))
        .order_by(Item::id.asc())
        .select(Item::name)
        .all(db)
        .await
        .unwrap();
    json!({"qualified": qualified, "plain": plain})
}

/// K05 pluck replaces an earlier select. Loco's `select` is the projection itself, so the earlier
/// `select(:kind)` of the Rails relation has no counterpart: only the plucked column is selected.
async fn k05(db: &Db) -> Value {
    let rows: Vec<String> = Item::query()
        .order_by(Item::id.asc())
        .select(Item::name)
        .limit(4)
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// K06 distinct with order, limit and offset.
async fn k06(db: &Db) -> Value {
    let kinds: Vec<String> = Item::query()
        .distinct()
        .order_by(Item::kind.asc())
        .select(Item::kind)
        .all(db)
        .await
        .unwrap();
    let page: Vec<String> = Item::query()
        .distinct()
        .order_by(Item::kind.asc())
        .limit(2)
        .offset(1)
        .select(Item::kind)
        .all(db)
        .await
        .unwrap();
    let levels: Vec<i32> = Item::query()
        .distinct()
        .order_by(Item::level.desc())
        .select(Item::level)
        .all(db)
        .await
        .unwrap();
    json!({"kinds": kinds, "page": page, "levels": levels})
}

/// K07 pick and ids, including empty relations.
async fn k07(db: &Db) -> Value {
    let top: Option<String> = Item::query()
        .order_by(Item::level.desc())
        .select(Item::name)
        .first(db)
        .await
        .unwrap();
    let null_qty: Option<Option<i32>> = Item::filter(Item::name.eq("saw"))
        .select(Item::qty)
        .first(db)
        .await
        .unwrap();
    let none: Option<String> = Item::filter(Item::name.eq("nothing"))
        .select(Item::name)
        .first(db)
        .await
        .unwrap();
    let active = ids(Item::filter(Item::active.eq(false))
        .order_by(Item::id.asc())
        .ids(db)
        .await
        .unwrap());
    let limited = ids(Item::query()
        .order_by(Item::id.desc())
        .limit(3)
        .ids(db)
        .await
        .unwrap());
    let empty_ids = ids(Item::filter(Item::kind.eq("wood")).ids(db).await.unwrap());
    let empty_pluck: Vec<String> = Item::filter(Item::kind.eq("wood"))
        .select(Item::name)
        .all(db)
        .await
        .unwrap();
    json!({"top": top, "null_qty": null_qty, "none": none, "inactive": active,
           "limited": limited, "empty_ids": empty_ids, "empty_pluck": empty_pluck})
}

/// K08 through an association.
async fn k08(db: &Db) -> Value {
    let toys = Category::find_by(Category::name.eq("toys"), db)
        .await
        .unwrap()
        .unwrap();
    let names: Vec<String> = toys
        .related(Category::items)
        .order_by(Item::id.asc())
        .select(Item::name)
        .all(db)
        .await
        .unwrap();
    let kinds: Vec<String> = toys
        .related(Category::items)
        .distinct()
        .order_by(Item::kind.asc())
        .select(Item::kind)
        .all(db)
        .await
        .unwrap();
    let empty = Category::find_by(Category::name.eq("empty"), db)
        .await
        .unwrap()
        .unwrap();
    let none: Vec<String> = empty
        .related(Category::items)
        .select(Item::name)
        .all(db)
        .await
        .unwrap();
    let empty_ids = ids(empty.related(Category::items).ids(db).await.unwrap());
    json!({"names": names, "kinds": kinds, "none": none, "empty_ids": empty_ids})
}
