//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;

use loco_orm::excluded;
use loco_orm::expr::{count, count_distinct, count_of, date, sum};
use loco_orm::prelude::*;
use loco_orm::sql::{abs, case, cast, rank, Window};
use loco_orm::{LikePattern, Transaction};
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::schema::{
    Product, Reservation, StockLevel, StockMove, Transfer, TransferLine, Warehouse,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("W01", |db| Box::pin(w01(db))),
    ("W02", |db| Box::pin(w02(db))),
    ("W03", |db| Box::pin(w03(db))),
    ("W04", |db| Box::pin(w04(db))),
    ("W05", |db| Box::pin(w05(db))),
    ("W06", |db| Box::pin(w06(db))),
    ("W07", |db| Box::pin(w07(db))),
    ("W08", |db| Box::pin(w08(db))),
    ("W10", |db| Box::pin(w10(db))),
    ("W11", |db| Box::pin(w11(db))),
    ("W12", |db| Box::pin(w12(db))),
    ("W09", |db| Box::pin(w09(db))),
    ("W13", |db| Box::pin(w13(db))),
    ("W15", |db| Box::pin(w15(db))),
    ("W16", |db| Box::pin(w16(db))),
    ("W17", |db| Box::pin(w17(db))),
    ("W18", |db| Box::pin(w18(db))),
    ("W19", |db| Box::pin(w19(db))),
    ("W20", |db| Box::pin(w20(db))),
    ("W21", |db| Box::pin(w21(db))),
    ("W22", |db| Box::pin(w22(db))),
    ("W23", |db| Box::pin(w23(db))),
    ("W24", |db| Box::pin(w24(db))),
    ("W25", |db| Box::pin(w25(db))),
];

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn now() -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0).unwrap()
}

fn wh(n: i64) -> Id<Warehouse> {
    Id::new(n)
}
fn pr(n: i64) -> Id<Product> {
    Id::new(n)
}

fn level(w: i64, p: i64) -> Cond<StockLevel> {
    StockLevel::warehouse_id.eq(wh(w)) & StockLevel::product_id.eq(pr(p))
}

/// Receive `qty` of product `p` into warehouse `w`: upsert the level, log the move.
async fn receive(tx: &Transaction<'_>, w: i64, p: i64, qty: i32) -> Result<()> {
    StockLevel::upsert(
        StockLevel::new()
            .warehouse_id(wh(w))
            .product_id(pr(p))
            .on_hand(qty)
            .reserved(0),
    )
    .on_conflict((StockLevel::warehouse_id, StockLevel::product_id))
    .set(
        StockLevel::on_hand,
        StockLevel::on_hand + excluded(StockLevel::on_hand),
    )
    .run(tx)
    .await?;
    StockMove::new()
        .warehouse_id(wh(w))
        .product_id(pr(p))
        .kind("receipt")
        .qty(qty)
        .reason(None::<String>)
        .moved_at(now())
        .transfer_id(None::<Id<Transfer>>)
        .create(tx)
        .await?;
    Ok(())
}

/// W01 on-hand and reserved totals per warehouse, by warehouse id.
async fn w01(db: &Db) -> Value {
    let rows: Vec<(Id<Warehouse>, Option<i64>, Option<i64>)> = StockLevel::query()
        .join(StockLevel::warehouse)
        .group_by(Warehouse::id)
        .select((
            Warehouse::id,
            sum(StockLevel::on_hand),
            sum(StockLevel::reserved),
        ))
        .order_by(Warehouse::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(w, o, r)| json!({"wh": w.get(), "on_hand": o, "reserved": r}))
        .collect::<Vec<_>>())
}

/// W02 stock value per warehouse: sum(on_hand * unit_cost), 2 places.
async fn w02(db: &Db) -> Value {
    let rows: Vec<(Id<Warehouse>, Option<Decimal>)> = StockLevel::query()
        .join(StockLevel::warehouse)
        .join(StockLevel::product)
        .group_by(Warehouse::id)
        .select((
            Warehouse::id,
            sum(Product::unit_cost * cast::<Decimal, _>(StockLevel::on_hand)),
        ))
        .order_by(Warehouse::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(w, v)| json!({"wh": w.get(), "value": v.map(|d| dec(d, 2))}))
        .collect::<Vec<_>>())
}

/// W03 receive into a new level (2,2) and an existing one (1,2), by upsert with an expression.
async fn w03(db: &Db) -> Value {
    let r: Result<(), String> = db
        .transaction(async |tx| {
            receive(tx, 2, 2, 10).await?;
            receive(tx, 1, 2, 5).await?;
            Ok(())
        })
        .await
        .map_err(|e: Error| e.label().to_string());
    let rows = StockLevel::filter(level(2, 2) | level(1, 2))
        .order_by(StockLevel::warehouse_id)
        .order_by(StockLevel::product_id)
        .all(db)
        .await
        .unwrap();
    let moves = StockMove::query().count(db).await.unwrap();
    json!({"ok": r.is_ok(), "moves": moves,
           "levels": rows.iter().map(|l| json!([l.warehouse_id.get(), l.product_id.get(), l.on_hand, l.reserved])).collect::<Vec<_>>()})
}

/// W04 issue more than on hand: check_violation, the move is rolled back with it.
async fn w04(db: &Db) -> Value {
    let before = StockMove::query().count(db).await.unwrap();
    let r: Result<(), Error> = db
        .transaction(async |tx| {
            StockMove::new()
                .warehouse_id(wh(1))
                .product_id(pr(1))
                .kind("issue")
                .qty(-100)
                .reason("oversell")
                .moved_at(now())
                .transfer_id(None::<Id<Transfer>>)
                .create(tx)
                .await?;
            StockLevel::filter(level(1, 1))
                .change()
                .on_hand(StockLevel::on_hand - 100)
                .update_all(tx)
                .await?;
            Ok(())
        })
        .await;
    let after = StockMove::query().count(db).await.unwrap();
    let l = StockLevel::find((wh(1), pr(1)), db).await.unwrap();
    json!({"err": r.err().map(|e| e.label().to_string()), "moves": [before, after], "on_hand": l.on_hand})
}

/// W05 reserve: the first order fits, the second exceeds what is available.
async fn w05(db: &Db) -> Value {
    async fn reserve(db: &Db, order: &str, w: i64, p: i64, qty: i32) -> Result<i64, String> {
        db.transaction(async |tx| {
            let l = StockLevel::find((wh(w), pr(p)), tx).await?;
            if l.on_hand - l.reserved < qty {
                return Ok(Err("conflict".to_string()));
            }
            let r = Reservation::new()
                .order_ref(order)
                .product_id(pr(p))
                .warehouse_id(wh(w))
                .qty(qty)
                .status("active")
                .created_at(now())
                .expires_at(now() + chrono::Duration::days(2))
                .create(tx)
                .await?;
            StockLevel::filter(level(w, p))
                .change()
                .reserved(StockLevel::reserved + qty)
                .update_all(tx)
                .await?;
            Ok(Ok(*r.id.get()))
        })
        .await
        .map_err(|e: Error| e.label().to_string())
        .and_then(|r| r)
    }
    let a = reserve(db, "SO-0100", 1, 1, 5).await;
    let b = reserve(db, "SO-0101", 1, 1, 1000).await;
    let c = reserve(db, "SO-0100", 1, 2, 1).await;
    let l = StockLevel::find((wh(1), pr(1)), db).await.unwrap();
    json!({"first": a, "second": b, "dup_ref": c, "reserved": l.reserved, "on_hand": l.on_hand})
}

/// W06 release expired active reservations and give their quantity back.
async fn w06(db: &Db) -> Value {
    let released: Vec<String> = db
        .transaction(async |tx| -> Result<Vec<String>> {
            let due = Reservation::filter(
                Reservation::status.eq("active") & Reservation::expires_at.lt(now()),
            )
            .order_by(Reservation::id)
            .all(tx)
            .await?;
            let mut refs = vec![];
            for r in due {
                StockLevel::filter(level(*r.warehouse_id.get(), *r.product_id.get()))
                    .change()
                    .reserved(StockLevel::reserved - r.qty)
                    .update_all(tx)
                    .await?;
                refs.push(r.order_ref.clone());
                r.change().status("released").update(tx).await?;
            }
            Ok(refs)
        })
        .await
        .unwrap();
    let total = StockLevel::query()
        .sum(StockLevel::reserved, db)
        .await
        .unwrap();
    let active = Reservation::filter(Reservation::status.eq("active"))
        .count(db)
        .await
        .unwrap();
    json!({"released": released, "reserved_total": total, "active": active})
}

/// W07 ship the draft transfer 3 (1->3) and receive the in-transit transfer 2 (2->3).
async fn w07(db: &Db) -> Value {
    let r: Result<(), String> = db
        .transaction(async |tx| -> Result<()> {
            // ship transfer 3
            let t = Transfer::find(Id::new(3), tx).await?;
            let lines = TransferLine::filter(TransferLine::transfer_id.eq(t.id))
                .order_by(TransferLine::id)
                .all(tx)
                .await?;
            for l in &lines {
                StockLevel::filter(level(*t.from_wh_id.get(), *l.product_id.get()))
                    .change()
                    .on_hand(StockLevel::on_hand - l.qty)
                    .update_all(tx)
                    .await?;
                StockMove::new()
                    .warehouse_id(t.from_wh_id)
                    .product_id(l.product_id)
                    .kind("transfer_out")
                    .qty(-l.qty)
                    .reason(None::<String>)
                    .moved_at(now())
                    .transfer_id(Some(t.id))
                    .create(tx)
                    .await?;
            }
            t.change().status("in_transit").update(tx).await?;
            // receive transfer 2
            let t = Transfer::find(Id::new(2), tx).await?;
            let lines = TransferLine::filter(TransferLine::transfer_id.eq(t.id))
                .order_by(TransferLine::id)
                .all(tx)
                .await?;
            for l in &lines {
                receive(tx, *t.to_wh_id.get(), *l.product_id.get(), l.qty).await?;
            }
            t.change()
                .status("received")
                .received_at(Some(now()))
                .update(tx)
                .await?;
            Ok(())
        })
        .await
        .map_err(|e: Error| e.label().to_string());
    let ts = Transfer::query()
        .order_by(Transfer::id)
        .all(db)
        .await
        .unwrap();
    let on_hand = StockLevel::query()
        .sum(StockLevel::on_hand, db)
        .await
        .unwrap();
    json!({"ok": r.is_ok(),
           "transfers": ts.iter().map(|t| json!([t.id.get(), t.status, t.received_at.is_some()])).collect::<Vec<_>>(),
           "on_hand_total": on_hand})
}

/// W08 a two-line shipment whose second line exceeds stock: the whole shipment rolls back.
async fn w08(db: &Db) -> Value {
    let before = StockLevel::query()
        .sum(StockLevel::on_hand, db)
        .await
        .unwrap();
    let r: Result<(), Error> = db
        .transaction(async |tx| {
            for (p, q) in [(1_i64, 2_i32), (2, 10_000)] {
                StockLevel::filter(level(1, p))
                    .change()
                    .on_hand(StockLevel::on_hand - q)
                    .update_all(tx)
                    .await?;
            }
            Ok(())
        })
        .await;
    let after = StockLevel::query()
        .sum(StockLevel::on_hand, db)
        .await
        .unwrap();
    json!({"err": r.err().map(|e| e.label().to_string()), "before": before, "after": after})
}

/// W10 moves by kind: count, net quantity and moved volume (sum of |qty|).
async fn w10(db: &Db) -> Value {
    let rows: Vec<(String, i64, Option<i64>, Option<i64>)> = StockMove::query()
        .group_by(StockMove::kind)
        .select((
            StockMove::kind,
            count(),
            sum(StockMove::qty),
            sum(abs(StockMove::qty)),
        ))
        .order_by(StockMove::kind)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(k, n, net, vol)| json!({"kind": k, "n": n, "net": net, "volume": vol}))
        .collect::<Vec<_>>())
}

/// W11 running balance of warehouse 1's moves per product, and each move's rank by size.
async fn w11(db: &Db) -> Value {
    let rows: Vec<(Id<StockMove>, Id<Product>, i32, Option<i64>, i64)> =
        StockMove::filter(StockMove::warehouse_id.eq(wh(1)))
            .select((
                StockMove::id,
                StockMove::product_id,
                StockMove::qty,
                sum(StockMove::qty).over(
                    Window::new()
                        .partition_by(StockMove::product_id)
                        .order_by(StockMove::id),
                ),
                rank().over(
                    Window::new()
                        .partition_by(StockMove::product_id)
                        .order_by(StockMove::qty.desc()),
                ),
            ))
            .order_by(StockMove::product_id)
            .order_by(StockMove::id)
            .all(db)
            .await
            .unwrap();
    json!(rows
        .into_iter()
        .map(|(i, p, q, run, rk)| json!([i.get(), p.get(), q, run, rk]))
        .collect::<Vec<_>>())
}

/// W12 products whose total on hand is below their reorder point, by sku.
async fn w12(db: &Db) -> Value {
    let rows: Vec<(String, Option<i64>, i32)> = StockLevel::query()
        .join(StockLevel::product)
        .group_by(Product::id)
        .having(sum(StockLevel::on_hand).lt(cast::<i64, _>(Product::reorder_point)))
        .select((
            Product::sku,
            sum(StockLevel::on_hand),
            Product::reorder_point,
        ))
        .order_by(Product::sku)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(s, t, r)| json!({"sku": s, "total": t, "reorder_point": r}))
        .collect::<Vec<_>>())
}

/// W09 levels whose on_hand differs from the sum of their ledger moves (correlated subquery).
async fn w09(db: &Db) -> Value {
    // Break two levels first so there is something to find.
    StockLevel::filter(level(1, 1))
        .change()
        .on_hand(StockLevel::on_hand + 1)
        .update_all(db)
        .await
        .unwrap();
    StockLevel::filter(level(3, 3))
        .change()
        .on_hand(StockLevel::on_hand - 2)
        .update_all(db)
        .await
        .unwrap();
    let ledger = StockMove::query()
        .correlate::<StockLevel>()
        .filter(
            StockMove::warehouse_id.eq(StockLevel::warehouse_id)
                & StockMove::product_id.eq(StockLevel::product_id),
        )
        .scalar(cast::<i64, _>(sum(StockMove::qty)));
    let rows = StockLevel::filter(cast::<i64, _>(StockLevel::on_hand).ne(ledger))
        .order_by(StockLevel::warehouse_id)
        .order_by(StockLevel::product_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|l| json!([l.warehouse_id.get(), l.product_id.get(), l.on_hand]))
        .collect::<Vec<_>>())
}

/// W13 transfers with their line counts, zero included; then those with no lines at all.
async fn w13(db: &Db) -> Value {
    Transfer::new()
        .from_wh_id(wh(3))
        .to_wh_id(wh(1))
        .status("draft")
        .created_at(now())
        .received_at(None::<Timestamp>)
        .create(db)
        .await
        .unwrap();
    let counts: Vec<(Id<Transfer>, i64)> = Transfer::query()
        .left_join(Transfer::lines)
        .group_by(Transfer::id)
        .select((Transfer::id, count_of(TransferLine::id)))
        .order_by(Transfer::id)
        .all(db)
        .await
        .unwrap();
    let empty = Transfer::filter(Transfer::lines.missing())
        .order_by(Transfer::id)
        .all(db)
        .await
        .unwrap();
    json!({"counts": counts.into_iter().map(|(i, n)| json!([i.get(), n])).collect::<Vec<_>>(),
           "empty": empty.iter().map(|t| t.id.get()).collect::<Vec<_>>()})
}

/// W15 ledger keyset page: three moves strictly after the cursor (moved_at, id), by that order.
async fn w15(db: &Db) -> Value {
    let cursor = (now(), Id::<StockMove>::new(20));
    let rows = StockMove::filter((StockMove::moved_at, StockMove::id).gt(cursor))
        .order_by(StockMove::moved_at)
        .order_by(StockMove::id)
        .limit(3)
        .all(db)
        .await
        .unwrap();
    json!(rows.iter().map(|m| m.id.get()).collect::<Vec<_>>())
}

/// W16 ledger in batches of 7: batch sizes and the net quantity.
async fn w16(db: &Db) -> Value {
    let mut sizes = vec![];
    let mut net = 0_i64;
    StockMove::query()
        .find_in_batches(7, db, async |batch: Vec<StockMove>| {
            sizes.push(batch.len());
            net += batch.iter().map(|m| i64::from(m.qty)).sum::<i64>();
            Ok(())
        })
        .await
        .unwrap();
    json!({"sizes": sizes, "net": net})
}

/// W17 optimistic lock on a product: two editors, the second one is stale.
async fn w17(db: &Db) -> Value {
    let a = Product::find(pr(1), db).await.unwrap();
    let b = Product::find(pr(1), db).await.unwrap();
    a.change().reorder_point(99).update(db).await.unwrap();
    let lost = b
        .change()
        .perishable(true)
        .update(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let p = Product::find(pr(1), db).await.unwrap();
    json!({"lost": lost, "reorder_point": p.reorder_point, "perishable": p.perishable, "version": p.lock_version})
}

/// W18 constraint labels: unique, foreign key, check (three kinds).
async fn w18(db: &Db) -> Value {
    let line = |t: i64, p: i64, q: i32| {
        TransferLine::new()
            .transfer_id(Id::new(t))
            .product_id(pr(p))
            .qty(q)
    };
    let dup = line(1, 1, 1)
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let fk = line(1, 999, 1)
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let zero = line(1, 7, 0)
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let code = Warehouse::new()
        .code("EAST")
        .name("again")
        .region("x")
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let selfmove = Transfer::new()
        .from_wh_id(wh(1))
        .to_wh_id(wh(1))
        .status("draft")
        .created_at(now())
        .received_at(None::<Timestamp>)
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let badkind = StockMove::new()
        .warehouse_id(wh(1))
        .product_id(pr(1))
        .kind("teleport")
        .qty(1)
        .reason(None::<String>)
        .moved_at(now())
        .transfer_id(None::<Id<Transfer>>)
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    json!({"dup": dup, "fk": fk, "zero": zero, "code": code, "selfmove": selfmove, "badkind": badkind})
}

/// W19 delete with a subquery: lines of draft transfers; then inactive reservations.
async fn w19(db: &Db) -> Value {
    let drafts = Transfer::filter(Transfer::status.eq("draft")).select(Transfer::id);
    let lines = TransferLine::filter(TransferLine::transfer_id.in_query(drafts))
        .delete_all(db)
        .await
        .unwrap();
    let res = Reservation::filter(Reservation::status.ne("active"))
        .delete_all(db)
        .await
        .unwrap();
    let left = TransferLine::query().count(db).await.unwrap();
    json!({"lines": lines, "reservations": res, "lines_left": left})
}

/// W20 bulk adjust: one multi-row insert, then the adjusted total.
async fn w20(db: &Db) -> Value {
    let rows: Vec<_> = (1..=4_i64)
        .map(|p| {
            StockMove::new()
                .warehouse_id(wh(1))
                .product_id(pr(p))
                .kind("adjust")
                .qty(p as i32 * 3)
                .reason("cycle count")
                .moved_at(now())
                .transfer_id(None::<Id<Transfer>>)
        })
        .collect();
    let n = StockMove::insert_many(rows).run(db).await.unwrap();
    let net = StockMove::filter(StockMove::kind.eq("adjust"))
        .sum(StockMove::qty, db)
        .await
        .unwrap();
    json!({"inserted": n, "net": net})
}

/// W21 order refs with LIKE metacharacters: literal `_` and `%`, and case-insensitive match.
async fn w21(db: &Db) -> Value {
    let under =
        Reservation::filter(Reservation::order_ref.like(LikePattern::new("SO\\_%").escape('\\')))
            .order_by(Reservation::order_ref)
            .all(db)
            .await
            .unwrap();
    let pct =
        Reservation::filter(Reservation::order_ref.like(LikePattern::new("%\\%").escape('\\')))
            .all(db)
            .await
            .unwrap();
    let ci = Reservation::filter(Reservation::order_ref.ilike("so-000%"))
        .count(db)
        .await
        .unwrap();
    json!({"under": under.iter().map(|r| r.order_ref.clone()).collect::<Vec<_>>(),
           "pct": pct.iter().map(|r| r.order_ref.clone()).collect::<Vec<_>>(), "ci": ci})
}

/// W22 reservations by day of expiry (extract day), count per day.
async fn w22(db: &Db) -> Value {
    let rows: Vec<(loco_orm::types::Date, i64)> = Reservation::query()
        .group_by(date(Reservation::expires_at))
        .select((date(Reservation::expires_at), count()))
        .order_by(date(Reservation::expires_at))
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(d, n)| json!([d.to_string(), n]))
        .collect::<Vec<_>>())
}

/// W23 inbound vs outbound quantity per warehouse with CASE sums.
async fn w23(db: &Db) -> Value {
    let rows: Vec<(Id<Warehouse>, Option<i64>, Option<i64>)> = StockMove::query()
        .group_by(StockMove::warehouse_id)
        .select((
            StockMove::warehouse_id,
            sum(case()
                .when(StockMove::qty.gt(0), StockMove::qty)
                .otherwise(0)),
            sum(case()
                .when(StockMove::qty.lt(0), StockMove::qty)
                .otherwise(0)),
        ))
        .order_by(StockMove::warehouse_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(w, i, o)| json!([w.get(), i, o]))
        .collect::<Vec<_>>())
}

/// W24 eager load: warehouses with their stocked product ids (sorted).
async fn w24(db: &Db) -> Value {
    let whs = Warehouse::query()
        .order_by(Warehouse::id)
        .with(Warehouse::stock_levels)
        .all(db)
        .await
        .unwrap();
    json!(whs
        .iter()
        .map(|w| {
            let mut ps: Vec<_> = w
                .stock_levels()
                .iter()
                .map(|l| *l.product_id.get())
                .collect();
            ps.sort();
            json!([w.code, ps])
        })
        .collect::<Vec<_>>())
}

/// W25 distinct products ever moved per warehouse, and whether anything was ever issued from #3.
async fn w25(db: &Db) -> Value {
    let rows: Vec<(Id<Warehouse>, i64)> = StockMove::query()
        .group_by(StockMove::warehouse_id)
        .select((
            StockMove::warehouse_id,
            count_distinct(StockMove::product_id),
        ))
        .order_by(StockMove::warehouse_id)
        .all(db)
        .await
        .unwrap();
    let issued = StockMove::filter(StockMove::warehouse_id.eq(wh(3)) & StockMove::kind.eq("issue"))
        .exists(db)
        .await
        .unwrap();
    json!({"distinct": rows.into_iter().map(|(w, n)| json!([w.get(), n])).collect::<Vec<_>>(), "issued_from_3": issued})
}
