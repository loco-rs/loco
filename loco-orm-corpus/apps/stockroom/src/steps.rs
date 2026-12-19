//! Stockroom steps I01..I10 (KPI 17 round, D1116): JSON reads, recursive CTE, CTE join, window
//! functions, insert_many/upsert_many with returning, joined update_all/delete_all, savepoints,
//! enum columns, decimal arithmetic. Written from the guide alone.

use std::future::Future;
use std::pin::Pin;

use chrono::{TimeZone, Utc};
use loco_orm::expr::{first_value, ntile, JsonPath};
use loco_orm::prelude::*;
use loco_orm::sql::*;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::schema::{Item, Kind, Location, StockMove};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("I01", |db| Box::pin(i01(db))),
    ("I02", |db| Box::pin(i02(db))),
    ("I03", |db| Box::pin(i03(db))),
    ("I04", |db| Box::pin(i04(db))),
    ("I05", |db| Box::pin(i05(db))),
    ("I06", |db| Box::pin(i06(db))),
    ("I07", |db| Box::pin(i07(db))),
    ("I08", |db| Box::pin(i08(db))),
    ("I09", |db| Box::pin(i09(db))),
    ("I10", |db| Box::pin(i10(db))),
];

fn now() -> Timestamp {
    Utc.with_ymd_and_hms(2025, 1, 1, 0, 30, 0).unwrap()
}

fn dec(d: &Decimal, scale: u32) -> String {
    let mut r = d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero);
    r.rescale(scale);
    r.to_string()
}

fn kind_str(k: &Kind) -> &'static str {
    match k {
        Kind::Tool => "tool",
        Kind::Part => "part",
        Kind::Fluid => "fluid",
        Kind::Packaging => "packaging",
    }
}

fn item_json(i: &Item) -> Value {
    json!([
        i.id.get(),
        i.sku,
        kind_str(&i.kind),
        dec(&i.price, 2),
        i.qty,
        i.attrs.0
    ])
}

/// stockroom.01 json_reads: key reads, numeric and boolean paths, a replaced document.
async fn i01(db: &Db) -> Value {
    let grey: Vec<String> = Item::filter(json_text(Item::attrs, "color").eq("grey"))
        .order(Item::sku)
        .select(Item::sku)
        .all(db)
        .await
        .unwrap();
    let no_color: Vec<String> = Item::filter(json_text(Item::attrs, "color").is_null())
        .order(Item::sku)
        .select(Item::sku)
        .all(db)
        .await
        .unwrap();
    let heavy = Item::filter(Item::attrs.number_at(&["weight"]).gt(0.5))
        .count(db)
        .await
        .unwrap();
    let hazardous: Vec<String> = Item::filter(Item::attrs.bool_at(&["hazard"]).eq(true))
        .order(Item::sku)
        .select(Item::sku)
        .all(db)
        .await
        .unwrap();
    let widest: Vec<String> = Item::filter(Item::attrs.number_at(&["dims", "w"]).is_not_null())
        .order((Item::attrs.number_at(&["dims", "w"]).desc(), Item::sku))
        .select(Item::sku)
        .all(db)
        .await
        .unwrap();
    let ham = Item::filter(Item::sku.eq("HAM-1")).sole(db).await.unwrap();
    ham.change()
        .set(
            Item::attrs,
            Json(json!({"color":"green","tags":["steel","hand","new"],"dims":{"w":31,"h":4}})),
        )
        .update(db)
        .await
        .unwrap();
    let after = Item::filter(Item::sku.eq("HAM-1")).sole(db).await.unwrap();
    json!({"grey": grey, "no_color": no_color, "heavy": heavy, "hazardous": hazardous,
           "widest": widest, "ham": after.attrs.0})
}

#[model(table_name = "tree", primary_key = none)]
pub struct Tree {
    pub id: Id<Location>,
    pub depth: i64,
}

/// stockroom.02 recursive_cte: every location under the warehouse with its depth.
async fn i02(db: &Db) -> Value {
    let root = Location::filter(Location::name.eq("Warehouse"))
        .sole(db)
        .await
        .unwrap();
    let tree = Query::<Tree>::recursive_cte(
        Location::filter(Location::id.eq(root.id)).select((Location::id, val(0i64))),
        |t| {
            t.join_on::<Location, _, _>(Location::parent_id.eq(Tree::id))
                .select((Location::id, Tree::depth + 1))
        },
    );
    let rows: Vec<(String, i64)> = Location::query()
        .with_cte(&tree)
        .join_on::<Tree, _, _>(Tree::id.eq(Location::id))
        .order((Tree::depth, Location::name))
        .select((Location::name, Tree::depth))
        .all(db)
        .await
        .unwrap();
    let deepest = rows.iter().map(|r| r.1).max();
    json!({"rows": rows, "deepest": deepest})
}

#[model(table_name = "item_totals", primary_key = none)]
pub struct ItemTotal {
    pub item_id: Id<Item>,
    pub net: Option<i64>,
    pub n: i64,
}

/// stockroom.03 cte_join: per-item move totals as a CTE, joined back to items.
async fn i03(db: &Db) -> Value {
    let totals = Query::<ItemTotal>::cte(StockMove::query().group(StockMove::item_id).select((
        StockMove::item_id,
        sum(StockMove::delta),
        count(),
    )));
    let rows: Vec<(String, Option<i64>, i64)> = Item::query()
        .with_cte(&totals)
        .join_on::<ItemTotal, _, _>(ItemTotal::item_id.eq(Item::id))
        .filter(ItemTotal::net.gt(100))
        .order(Item::sku)
        .select((Item::sku, ItemTotal::net, ItemTotal::n))
        .all(db)
        .await
        .unwrap();
    json!({"rows": rows})
}
/// stockroom.04 windows: running sum, lag, row_number, ntile, first_value, moving sum.
async fn i04(db: &Db) -> Value {
    macro_rules! per_item {
        () => {
            Window::new()
                .partition_by(StockMove::item_id)
                .order(StockMove::id)
        };
    }
    type Row = (
        Id<StockMove>,
        Id<Item>,
        i32,
        Option<i64>,
        Option<i32>,
        i64,
        i32,
        i32,
        Option<i64>,
    );
    let rows: Vec<Row> = StockMove::query()
        .order(StockMove::id)
        .select((
            StockMove::id,
            StockMove::item_id,
            StockMove::delta,
            sum(StockMove::delta).over(per_item!()),
            lag(StockMove::delta).over(per_item!()),
            row_number().over(per_item!()),
            ntile(4).over(Window::new().order(StockMove::id)),
            first_value(StockMove::delta).over(per_item!().frame(Frame::rows(
                Bound::UnboundedPreceding,
                Bound::UnboundedFollowing,
            ))),
            sum(StockMove::delta).over(
                Window::new()
                    .order(StockMove::id)
                    .frame(Frame::rows(Bound::Preceding(1), Bound::CurrentRow)),
            ),
        ))
        .all(db)
        .await
        .unwrap();
    json!({"rows": rows})
}
/// stockroom.05 insert_many_returning: items and moves inserted in a transaction, read back.
async fn i05(db: &Db) -> Value {
    let shelf = Location::filter(Location::name.eq("Shelf A1"))
        .sole(db)
        .await
        .unwrap();
    let out = db
        .transaction(async |tx| {
            let items = Item::insert_all([
                Item::new()
                    .set(Item::sku, "TAP-1")
                    .set(Item::name, "Tape")
                    .set(Item::kind, Kind::Packaging)
                    .set(Item::price, Decimal::new(325, 2))
                    .set(Item::qty, 80)
                    .set(
                        Item::attrs,
                        Json(json!({"color":"brown","tags":["sticky"],"weight":0.2})),
                    ),
                Item::new()
                    .set(Item::sku, "DRL-1")
                    .set(Item::name, "Drill")
                    .set(Item::kind, Kind::Tool)
                    .set(Item::price, Decimal::new(8999, 2))
                    .set(Item::qty, 5)
                    .set(
                        Item::attrs,
                        Json(json!({"color":"red","tags":[],"dims":{"w":22,"h":8},"hazard":false})),
                    ),
                Item::new()
                    .set(Item::sku, "WSH-8")
                    .set(Item::name, "Washer M8")
                    .set(Item::kind, Kind::Part)
                    .set(Item::price, Decimal::new(5, 2))
                    .set(Item::qty, 5000)
                    .set(Item::attrs, Json(json!({"tags":["m8"],"weight":0.01}))),
            ])
            .returning(tx)
            .await?;
            let moves = StockMove::insert_all(items.iter().enumerate().map(|(n, i)| {
                let m = StockMove::new()
                    .set(StockMove::item_id, i.id)
                    .set(StockMove::location_id, shelf.id)
                    .set(StockMove::delta, i.qty)
                    .set(StockMove::unit_cost, i.price * Decimal::new(6, 1))
                    .set(StockMove::moved_at, now());
                // The same keys in every row (Rails' `insert_all`): the others carry an explicit NULL.
                if n == 1 {
                    m.set(
                        StockMove::meta,
                        Some(Json(json!({"po":"P9","batch":{"id":9,"ok":false}}))),
                    )
                } else {
                    m.set(StockMove::meta, None)
                }
            }))
            .returning(tx)
            .await?;
            Ok::<_, Error>((items, moves))
        })
        .await
        .unwrap();
    let moves: Vec<Value> = out
        .1
        .iter()
        .map(|m| {
            json!([
                m.delta,
                dec(&m.unit_cost, 4),
                m.meta.as_ref().map(|j| j.0.clone())
            ])
        })
        .collect();
    json!({"items": out.0.iter().map(item_json).collect::<Vec<_>>(), "moves": moves,
           "total": Item::query().count(db).await.unwrap()})
}
/// stockroom.06 upsert_many_returning: one existing sku is updated, one is new.
async fn i06(db: &Db) -> Value {
    let rows = [
        Item::new()
            .set(Item::sku, "HAM-1")
            .set(Item::name, "Hammer")
            .set(Item::kind, Kind::Tool)
            .set(Item::price, Decimal::new(1300, 2))
            .set(Item::qty, 10)
            .set(Item::attrs, Json(json!({"color":"x"}))),
        Item::new()
            .set(Item::sku, "LMP-1")
            .set(Item::name, "Lamp")
            .set(Item::kind, Kind::Tool)
            .set(Item::price, Decimal::new(2450, 2))
            .set(Item::qty, 3)
            .set(Item::attrs, Json(json!({"color":"white","tags":["led"]}))),
    ];
    let back = Item::upsert_all(rows)
        .on_conflict(Item::sku)
        .set(Item::price, excluded(Item::price))
        .set(Item::qty, Item::qty + excluded(Item::qty))
        .returning(db)
        .await
        .unwrap();
    let mut back: Vec<Value> = back.iter().map(item_json).collect();
    back.sort_by_key(|v| v[0].as_i64());
    json!({"rows": back, "count": Item::query().count(db).await.unwrap()})
}
/// stockroom.07 joined_writes: a joined update_all copying a column, a joined delete_all, an
/// expression update_all.
async fn i07(db: &Db) -> Value {
    let repriced = StockMove::query()
        .joins(StockMove::item)
        .filter(Item::kind.eq(Kind::Packaging))
        .change()
        .set(StockMove::unit_cost, joined::<StockMove, _>(Item::price))
        .update_all(db)
        .await
        .unwrap();
    let removed = StockMove::query()
        .joins(StockMove::item)
        .filter(Item::kind.eq(Kind::Fluid))
        .delete_all(db)
        .await
        .unwrap();
    let bumped = Item::filter(Item::kind.eq(Kind::Part))
        .change()
        .set(Item::qty, Item::qty + 5)
        .update_all(db)
        .await
        .unwrap();
    let costs: Vec<(i32, String)> = StockMove::query()
        .joins(StockMove::item)
        .filter(Item::kind.eq(Kind::Packaging))
        .order(StockMove::id)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|m| (m.delta, dec(&m.unit_cost, 4)))
        .collect();
    let parts: Vec<(String, i32)> = Item::filter(Item::kind.eq(Kind::Part))
        .order(Item::sku)
        .all(db)
        .await
        .unwrap()
        .iter()
        .map(|i| (i.sku.clone(), i.qty))
        .collect();
    json!({"repriced": repriced, "removed": removed, "bumped": bumped, "costs": costs,
           "parts": parts, "moves": StockMove::query().count(db).await.unwrap()})
}
/// stockroom.08 savepoints: a nested block that fails is undone alone; a rollback-only outer
/// transaction undoes everything.
async fn i08(db: &Db) -> Value {
    let shelf = Location::filter(Location::name.eq("Shelf A2"))
        .sole(db)
        .await
        .unwrap();
    let ham = Item::filter(Item::sku.eq("HAM-1")).sole(db).await.unwrap();
    let saw = Item::filter(Item::sku.eq("SAW-1")).sole(db).await.unwrap();
    let (kept, failed) = db
        .transaction(async |tx| {
            Item::filter(Item::sku.eq("HAM-1"))
                .change()
                .set(Item::qty, Item::qty - 1)
                .update_all(tx)
                .await?;
            let ok = tx
                .transaction(async |sp| {
                    StockMove::new()
                        .set(StockMove::item_id, saw.id)
                        .set(StockMove::location_id, shelf.id)
                        .set(StockMove::delta, -3)
                        .set(StockMove::unit_cost, Decimal::new(1700, 2))
                        .set(StockMove::moved_at, now())
                        .insert(sp)
                        .await?;
                    Ok::<_, Error>(())
                })
                .await;
            let bad = tx
                .transaction(async |sp| {
                    Item::filter(Item::sku.eq("HAM-1"))
                        .change()
                        .set(Item::qty, 0)
                        .update_all(sp)
                        .await?;
                    Item::new()
                        .set(Item::sku, "HAM-1")
                        .set(Item::name, "Dup")
                        .set(Item::kind, Kind::Tool)
                        .set(Item::price, Decimal::new(1, 0))
                        .set(Item::qty, 1)
                        .set(Item::attrs, Json(json!({})))
                        .insert(sp)
                        .await?;
                    Ok::<_, Error>(())
                })
                .await;
            Ok::<_, Error>((ok.is_ok(), bad.is_err()))
        })
        .await
        .unwrap();
    let after_commit = Item::find(ham.id, db).await.unwrap().qty;
    db.transaction(async |tx| {
        Item::filter(Item::sku.eq("SAW-1"))
            .change()
            .set(Item::qty, 0)
            .update_all(tx)
            .await?;
        StockMove::filter(StockMove::item_id.eq(saw.id))
            .delete_all(tx)
            .await?;
        tx.set_rollback_only();
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    let saw_after = Item::find(saw.id, db).await.unwrap().qty;
    let saw_moves = StockMove::filter(StockMove::item_id.eq(saw.id))
        .count(db)
        .await
        .unwrap();
    json!({"nested_ok": kept, "nested_failed": failed, "ham_qty": after_commit,
           "saw_qty": saw_after, "saw_moves": saw_moves})
}
/// stockroom.09 enums: filter, IN list, grouped counts, a change, an ordered read.
async fn i09(db: &Db) -> Value {
    let tools: Vec<String> = Item::filter(Item::kind.eq(Kind::Tool))
        .order(Item::sku)
        .select(Item::sku)
        .all(db)
        .await
        .unwrap();
    let some: i64 = Item::filter(Item::kind.in_list([Kind::Fluid, Kind::Packaging]))
        .count(db)
        .await
        .unwrap();
    let not_part: i64 = Item::filter(Item::kind.ne(Kind::Part))
        .count(db)
        .await
        .unwrap();
    let before: Vec<(Kind, i64)> = Item::query()
        .group(Item::kind)
        .order(Item::kind)
        .select((Item::kind, count()))
        .all(db)
        .await
        .unwrap();
    let moved = Item::filter(Item::kind.eq(Kind::Fluid) & Item::qty.gt(30))
        .change()
        .set(Item::kind, Kind::Part)
        .update_all(db)
        .await
        .unwrap();
    let after: Vec<(Kind, i64)> = Item::query()
        .group(Item::kind)
        .order(Item::kind)
        .select((Item::kind, count()))
        .all(db)
        .await
        .unwrap();
    let norm = |v: Vec<(Kind, i64)>| -> Vec<Value> {
        v.iter().map(|(k, n)| json!([kind_str(k), n])).collect()
    };
    json!({"tools": tools, "some": some, "not_part": not_part, "before": norm(before),
           "moved": moved, "after": norm(after)})
}
/// stockroom.10 decimals: grouped sums of price * qty, averages, and exact client-side
/// arithmetic with half-away-from-zero rounding.
async fn i10(db: &Db) -> Value {
    let by_kind: Vec<(Kind, Option<Decimal>)> = Item::query()
        .group(Item::kind)
        .order(Item::kind)
        .select((Item::kind, sum(Item::price * cast::<Decimal, _>(Item::qty))))
        .all(db)
        .await
        .unwrap();
    let by_kind: Vec<Value> = by_kind
        .iter()
        .map(|(k, v)| json!([kind_str(k), v.as_ref().map(|d| dec(d, 2))]))
        .collect();
    let avg_cost: Vec<(Id<Item>, Option<Decimal>)> = StockMove::filter(StockMove::delta.gt(0))
        .group(StockMove::item_id)
        .order(StockMove::item_id)
        .select((StockMove::item_id, avg_decimal(StockMove::unit_cost)))
        .all(db)
        .await
        .unwrap();
    let avg_cost: Vec<Value> = avg_cost
        .iter()
        .map(|(i, v)| json!([i.get(), v.as_ref().map(|d| dec(d, 4))]))
        .collect();
    let items = Item::query().order(Item::sku).all(db).await.unwrap();
    let tax = Decimal::new(1075, 3);
    let gross: Vec<Value> = items
        .iter()
        .map(|i| {
            json!([
                i.sku,
                dec(&(i.price * tax), 2),
                dec(&(i.price * Decimal::from(i.qty)), 2)
            ])
        })
        .collect();
    let total = items
        .iter()
        .fold(Decimal::ZERO, |acc, i| acc + i.price * Decimal::from(i.qty));
    let cheapest = Item::query()
        .order(Item::price)
        .limit(2)
        .all(db)
        .await
        .unwrap();
    json!({"by_kind": by_kind, "avg_cost": avg_cost, "gross": gross, "total": dec(&total, 2),
           "cheapest": cheapest.iter().map(|i| json!([i.sku, dec(&i.price, 2)])).collect::<Vec<_>>()})
}

#[allow(dead_code)]
fn unused(_: &Location, _: &StockMove, _: Kind) {
    let _ = (now(), dec(&Decimal::ZERO, 2));
}
