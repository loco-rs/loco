//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{Error, Isolation};
use serde_json::{json, Value};

use crate::schema::{BomLine, Item, Reservation, StockLevel, StockMove, Warehouse};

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
    ("W09", |db| Box::pin(w09(db))),
    ("W10", |db| Box::pin(w10(db))),
    ("W11", |db| Box::pin(w11(db))),
    ("W12", |db| Box::pin(w12(db))),
    ("W13", |db| Box::pin(w13(db))),
    ("W14", |db| Box::pin(w14(db))),
    ("W15", |db| Box::pin(w15(db))),
    ("W16", |db| Box::pin(w16(db))),
    ("W17", |db| Box::pin(w17(db))),
    ("W18", |db| Box::pin(w18(db))),
    ("W19", |db| Box::pin(w19(db))),
    ("W20", |db| Box::pin(w20(db))),
];

// ------------------------------------------------------------------------------------------
// helpers
// ------------------------------------------------------------------------------------------

/// A step-level failure: the label the step prints.
struct Fail(String);

impl From<Error> for Fail {
    fn from(e: Error) -> Self {
        Fail(e.label().to_string())
    }
}

fn err_json(f: Fail) -> Value {
    json!({ "error": f.0 })
}

fn money(mut p: Decimal) -> String {
    p.rescale(2);
    p.to_string()
}

async fn wh(_db: &Db, code: &str) -> Warehouse {
    Warehouse::filter(Warehouse::code.eq(code))
        .first()
        .await
        .unwrap()
        .unwrap()
}

async fn item(_db: &Db, sku: &str) -> Item {
    Item::filter(Item::sku.eq(sku))
        .first()
        .await
        .unwrap()
        .unwrap()
}

async fn lvl(db: &Db, w: &str, sku: &str) -> StockLevel {
    let (w, i) = (wh(db, w).await, item(db, sku).await);
    StockLevel::filter(
        StockLevel::warehouse_id.eq(*w.id.get()) & StockLevel::item_id.eq(*i.id.get()),
    )
    .first()
    .await
    .unwrap()
    .unwrap()
}

async fn reload(_db: &Db, l: &StockLevel) -> StockLevel {
    StockLevel::find(*l.id.get()).await.unwrap()
}

async fn moves_of(_db: &Db, l: &StockLevel) -> i64 {
    StockMove::filter(StockMove::warehouse_id.eq(l.warehouse_id) & StockMove::item_id.eq(l.item_id))
        .count()
        .await
        .unwrap()
}

async fn mv(
    e: &impl Writes<StockMove>,
    l: &StockLevel,
    delta: i32,
    kind: &str,
    reference: &str,
) -> Result<(), Fail> {
    StockMove::new()
        .set(StockMove::warehouse_id, l.warehouse_id)
        .set(StockMove::item_id, l.item_id)
        .set(StockMove::delta, delta)
        .set(StockMove::kind, kind)
        .set(StockMove::reference, Some(reference.to_string()))
        .insert()
        .on(e)
        .await?;
    Ok(())
}

fn level_json(l: &StockLevel) -> Value {
    json!({"on_hand": l.on_hand, "reserved": l.reserved, "lock_version": l.lock_version})
}

// ------------------------------------------------------------------------------------------
// W01-W03: ledger-backed moves
// ------------------------------------------------------------------------------------------

async fn w01(db: &Db) -> Value {
    let l = lvl(db, "EAST", "TUBES").await;
    let out: Result<(), Fail> = db
        .transaction(async |tx| {
            l.clone()
                .change()
                .set(StockLevel::on_hand, StockLevel::on_hand + 7)
                .update()
                .await?;
            mv(tx, &l, 7, "receipt", "PO-1").await?;
            Ok(())
        })
        .await;
    if let Err(f) = out {
        return err_json(f);
    }
    let after = reload(db, &l).await;
    json!({"level": level_json(&after), "moves": moves_of(db, &l).await})
}

async fn w02(db: &Db) -> Value {
    let src = lvl(db, "EAST", "SPOKE").await;
    let dst = lvl(db, "WEST", "SPOKE").await;
    let out: Result<(), Fail> = db
        .transaction(async |tx| {
            src.clone()
                .change()
                .set(StockLevel::on_hand, StockLevel::on_hand - 100)
                .update()
                .await?;
            dst.clone()
                .change()
                .set(StockLevel::on_hand, StockLevel::on_hand + 100)
                .update()
                .await?;
            mv(tx, &src, -100, "transfer_out", "TR-1").await?;
            mv(tx, &dst, 100, "transfer_in", "TR-1").await?;
            Ok(())
        })
        .await;
    if let Err(f) = out {
        return err_json(f);
    }
    let net = StockMove::filter(StockMove::reference.eq("TR-1"))
        .sum(StockMove::delta)
        .await
        .unwrap();
    json!({
        "src": level_json(&reload(db, &src).await),
        "dst": level_json(&reload(db, &dst).await),
        "net": net,
    })
}

async fn w03(db: &Db) -> Value {
    let l = lvl(db, "EAST", "SEAT").await;
    let out: Result<(), Fail> = db
        .transaction(async |tx| {
            mv(tx, &l, -20, "issue", "SO-X").await?;
            l.clone()
                .change()
                .set(StockLevel::on_hand, StockLevel::on_hand - 20)
                .update()
                .await?;
            Ok(())
        })
        .await;
    let after = reload(db, &l).await;
    json!({
        "result": out.err().map(|f| f.0),
        "on_hand": after.on_hand,
        "moves": moves_of(db, &l).await,
    })
}

// ------------------------------------------------------------------------------------------
// W04-W06: concurrency
// ------------------------------------------------------------------------------------------

fn is_busy(e: &Error) -> bool {
    e.label() == "busy" || e.is_retryable()
}

async fn racer_decrement(
    db: Db,
    gate: std::sync::Arc<tokio::sync::Barrier>,
    l: StockLevel,
    n: usize,
) -> &'static str {
    gate.wait().await;
    let mut tries = 0;
    loop {
        let out: Result<u64, Error> = db
            .transaction(async |_tx| {
                let won = StockLevel::filter(StockLevel::id.eq(l.id) & StockLevel::on_hand.ge(1))
                    .change()
                    .set(StockLevel::on_hand, StockLevel::on_hand - 1)
                    .update_all()
                    .await?;
                if won == 1 {
                    StockMove::new()
                        .set(StockMove::warehouse_id, l.warehouse_id)
                        .set(StockMove::item_id, l.item_id)
                        .set(StockMove::delta, -1)
                        .set(StockMove::kind, "issue")
                        .set(StockMove::reference, Some(format!("race-{n}")))
                        .insert()
                        .await?;
                }
                Ok(won)
            })
            .await;
        match out {
            Ok(1) => return "won",
            Ok(_) => return "lost",
            Err(e) if is_busy(&e) && tries < 8 => tries += 1,
            Err(_) => return "error",
        }
    }
}

async fn w04(db: &Db) -> Value {
    let l = lvl(db, "EAST", "SEAT").await;
    let gate = std::sync::Arc::new(tokio::sync::Barrier::new(20));
    let local = tokio::task::LocalSet::new();
    let mut hs = Vec::new();
    for n in 0..20 {
        hs.push(local.spawn_local(racer_decrement(db.clone(), gate.clone(), l.clone(), n)));
    }
    let mut outs: Vec<&str> = local
        .run_until(async {
            let mut v = Vec::new();
            for h in hs {
                v.push(h.await.unwrap());
            }
            v
        })
        .await;
    outs.sort();
    let won = outs.iter().filter(|o| **o == "won").count();
    let lost = outs.iter().filter(|o| **o == "lost").count();
    let issued = StockMove::filter(StockMove::reference.like("race-%"))
        .sum(StockMove::delta)
        .await
        .unwrap();
    let after = reload(db, &l).await;
    let out = json!({
        "won": won, "lost": lost, "errors": outs.len() - won - lost,
        "on_hand": after.on_hand, "issued": issued,
    });
    StockMove::filter(StockMove::reference.like("race-%"))
        .delete_all()
        .await
        .unwrap();
    out
}

async fn racer_reserve(
    db: Db,
    gate: std::sync::Arc<tokio::sync::Barrier>,
    l: StockLevel,
    n: usize,
) -> &'static str {
    gate.wait().await;
    let mut tries = 0;
    loop {
        let out: Result<bool, Fail> = db
            .transaction(async |tx| {
                let cur = StockLevel::filter(StockLevel::id.eq(l.id))
                    .lock()
                    .one()
                    .on(tx)
                    .await?;
                if cur.on_hand - cur.reserved < 3 {
                    return Ok(false);
                }
                Reservation::new()
                    .set(Reservation::warehouse_id, l.warehouse_id)
                    .set(Reservation::item_id, l.item_id)
                    .set(Reservation::qty, 3)
                    .set(Reservation::status, "active")
                    .set(Reservation::order_ref, Some(format!("race-{n}")))
                    .insert()
                    .await?;
                cur.change()
                    .set(StockLevel::reserved, StockLevel::reserved + 3)
                    .update()
                    .await?;
                Ok(true)
            })
            .await;
        match out {
            Ok(true) => return "reserved",
            Ok(false) => return "out_of_stock",
            Err(Fail(l))
                if (l == "busy"
                    || l == "deadlock"
                    || l == "serialization_failure"
                    || l == "lock_timeout"
                    || l == "statement_timeout")
                    && tries < 8 =>
            {
                tries += 1
            }
            Err(_) => return "error",
        }
    }
}

async fn w05(db: &Db) -> Value {
    let l = lvl(db, "EAST", "TYRE").await;
    let gate = std::sync::Arc::new(tokio::sync::Barrier::new(10));
    let local = tokio::task::LocalSet::new();
    let mut hs = Vec::new();
    for n in 0..10 {
        hs.push(local.spawn_local(racer_reserve(db.clone(), gate.clone(), l.clone(), n)));
    }
    let mut outs: Vec<&str> = local
        .run_until(async {
            let mut v = Vec::new();
            for h in hs {
                v.push(h.await.unwrap());
            }
            v
        })
        .await;
    outs.sort();
    let after = reload(db, &l).await;
    let active = Reservation::filter(
        Reservation::warehouse_id.eq(l.warehouse_id)
            & Reservation::item_id.eq(l.item_id)
            & Reservation::status.eq("active"),
    )
    .sum(Reservation::qty)
    .await
    .unwrap()
    .unwrap_or(0);
    let out = json!({
        "outcomes": outs, "reserved": after.reserved, "active_qty": active,
    });
    // put the level back so later table dumps do not depend on who won
    Reservation::filter(Reservation::order_ref.like("race-%"))
        .delete_all()
        .await
        .unwrap();
    after
        .change()
        .set(StockLevel::reserved, 6)
        .update()
        .await
        .unwrap();
    out
}

async fn w06(db: &Db) -> Value {
    let a = lvl(db, "WEST", "BOLT").await;
    let b = StockLevel::find(*a.id.get()).await.unwrap();
    let first = a
        .change()
        .set(StockLevel::on_hand, StockLevel::on_hand + 1)
        .update()
        .await;
    let second = b
        .change()
        .set(StockLevel::on_hand, StockLevel::on_hand + 2)
        .update()
        .await;
    json!({
        "first": first.map(|l| level_json(&l)).map_err(|e| e.label().to_string()),
        "second": second.map(|l| level_json(&l)).map_err(|e| e.label().to_string()),
    })
}

// ------------------------------------------------------------------------------------------
// W07-W09: multi-level BOM
// ------------------------------------------------------------------------------------------

#[model(table_name = "bom_walk")]
pub struct Walk {
    #[primary_key]
    pub item_id: i64,
    pub qty: i32,
}

#[model(table_name = "bom_reach")]
pub struct Reach {
    #[primary_key]
    pub item_id: i64,
}

async fn skus(_db: &Db) -> BTreeMap<i64, String> {
    Item::all()
        .await
        .unwrap()
        .into_iter()
        .map(|i| (*i.id.get(), i.sku))
        .collect()
}

async fn explode(db: &Db, root: &str) -> Vec<(String, i64)> {
    let root = item(db, root).await;
    let walk = Query::<Walk>::recursive_cte(
        BomLine::filter(BomLine::parent_id.eq(*root.id.get()))
            .select((BomLine::component_id, BomLine::qty_per)),
        |w| {
            w.join_on::<BomLine, _, _>(Walk::item_id.eq(BomLine::parent_id))
                .select((BomLine::component_id, Walk::qty * BomLine::qty_per))
        },
    );
    let rows: Vec<(i64, Option<i64>)> = Walk::query()
        .with_cte(&walk)
        .group(Walk::item_id)
        .select((Walk::item_id, sum(Walk::qty)))
        .all()
        .await
        .unwrap();
    let names = skus(db).await;
    let mut out: Vec<(String, i64)> = rows
        .into_iter()
        .map(|(i, q)| (names[&i].clone(), q.unwrap_or(0)))
        .collect();
    out.sort();
    out
}

async fn w07(db: &Db) -> Value {
    json!({"bike": explode(db, "BIKE").await, "trike": explode(db, "TRIKE").await,
           "wheel": explode(db, "WHEEL").await, "bolt": explode(db, "BOLT").await})
}

async fn reaches(_db: &Db, from: i64, to: i64) -> bool {
    let reach = Query::<Reach>::recursive_cte_distinct(
        BomLine::filter(BomLine::parent_id.eq(from)).select(BomLine::component_id),
        |r| {
            r.join_on::<BomLine, _, _>(Reach::item_id.eq(BomLine::parent_id))
                .select(BomLine::component_id)
        },
    );
    Reach::query()
        .with_cte(&reach)
        .filter(Reach::item_id.eq(to))
        .exists()
        .await
        .unwrap()
}

async fn w08(db: &Db) -> Value {
    // would the edge parent -> component close a loop? yes when component already reaches parent
    let n = skus(db).await;
    let id = |s: &str| *n.iter().find(|(_, v)| v.as_str() == s).unwrap().0;
    let mut out = Vec::new();
    for (p, c) in [
        ("RIM", "BIKE"),
        ("BELL", "RIM"),
        ("BOLT", "WHEEL"),
        ("WHEEL", "BIKE"),
        ("BIKE", "ALLOY"),
    ] {
        out.push(json!({"edge": format!("{p}>{c}"), "cycle": reaches(db, id(c), id(p)).await}));
    }
    // the database refuses the self edge
    let self_edge: Result<(), Fail> = db
        .transaction(async |_tx| {
            BomLine::new()
                .set(BomLine::parent_id, id("BOLT"))
                .set(BomLine::component_id, id("BOLT"))
                .set(BomLine::qty_per, 1)
                .insert()
                .await?;
            Ok(())
        })
        .await;
    json!({"edges": out, "self": self_edge.err().map(|f| f.0)})
}

async fn w09(db: &Db) -> Value {
    // units of each assembly buildable from what one warehouse has free, direct components only
    let mut out = BTreeMap::new();
    for w in ["EAST", "WEST", "SOUTH"] {
        let wid = *wh(db, w).await.id.get();
        let levels: BTreeMap<i64, i32> = StockLevel::filter(StockLevel::warehouse_id.eq(wid))
            .all()
            .await
            .unwrap()
            .into_iter()
            .map(|l| (l.item_id, l.on_hand - l.reserved))
            .collect();
        let names = skus(db).await;
        let mut per = BTreeMap::new();
        for p in ["BIKE", "TRIKE", "WHEEL", "FRAME"] {
            let pid = *item(db, p).await.id.get();
            let lines = BomLine::filter(BomLine::parent_id.eq(pid))
                .all()
                .await
                .unwrap();
            let can = lines
                .iter()
                .map(|b| levels.get(&b.component_id).copied().unwrap_or(0) / b.qty_per)
                .min();
            per.insert(names[&pid].clone(), can);
        }
        out.insert(w, per);
    }
    json!(out)
}

// ------------------------------------------------------------------------------------------
// W10-W12: aggregates
// ------------------------------------------------------------------------------------------

async fn w10(_db: &Db) -> Value {
    let rows: Vec<(String, Option<Decimal>, Option<i64>)> = StockLevel::query()
        .join_on::<Warehouse, _, _>(Warehouse::id.raw().eq(StockLevel::warehouse_id))
        .join_on::<Item, _, _>(Item::id.raw().eq(StockLevel::item_id))
        .group(Warehouse::code)
        .select((
            Warehouse::code,
            sum(Item::unit_cost * loco_orm::expr::cast::<Decimal, _>(StockLevel::on_hand)),
            sum(StockLevel::on_hand),
        ))
        .order(Warehouse::code)
        .all()
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(c, v, q)| json!({"code": c, "value": v.map(money), "units": q}))
        .collect::<Vec<_>>())
}

async fn w11(db: &Db) -> Value {
    let rows: Vec<(i64, Option<i64>, i64)> = StockLevel::query()
        .group(StockLevel::item_id)
        .having(sum(StockLevel::on_hand).lt(60))
        .select((StockLevel::item_id, sum(StockLevel::on_hand), count()))
        .order((sum(StockLevel::on_hand), StockLevel::item_id))
        .all()
        .await
        .unwrap();
    let names = skus(db).await;
    json!(rows
        .into_iter()
        .map(|(i, q, n)| json!([names[&i], q, n]))
        .collect::<Vec<_>>())
}

async fn w12(db: &Db) -> Value {
    let l = lvl(db, "SOUTH", "BELL").await;
    let out: Result<(u64, u64), Fail> = db
        .transaction(async |_tx| {
            let rows = (1..=5).map(|k| {
                StockMove::new()
                    .set(StockMove::warehouse_id, l.warehouse_id)
                    .set(StockMove::item_id, l.item_id)
                    .set(StockMove::delta, k)
                    .set(StockMove::kind, "adjust")
                    .set(StockMove::reference, Some(format!("bulk-{k}")))
            });
            let n = StockMove::insert_all(rows).run().await?;
            // the (warehouse, item) pair exists: the conflicting row is skipped, the new one is not
            let w = wh(db, "NORTH").await;
            let rows = [
                StockLevel::new()
                    .set(StockLevel::warehouse_id, l.warehouse_id)
                    .set(StockLevel::item_id, l.item_id)
                    .set(StockLevel::on_hand, 0)
                    .set(StockLevel::reserved, 0),
                StockLevel::new()
                    .set(StockLevel::warehouse_id, *w.id.get())
                    .set(StockLevel::item_id, l.item_id)
                    .set(StockLevel::on_hand, 0)
                    .set(StockLevel::reserved, 0),
            ];
            let m = StockLevel::insert_all(rows)
                .on_conflict_ignore()
                .run()
                .await?;
            Ok((n, m))
        })
        .await;
    match out {
        Ok((n, m)) => {
            json!({"moves": n, "levels": m, "net": StockMove::filter(StockMove::reference.like("bulk-%")).sum(StockMove::delta).await.unwrap()})
        }
        Err(f) => err_json(f),
    }
}

// ------------------------------------------------------------------------------------------
// W13-W16: constraints and bulk writes
// ------------------------------------------------------------------------------------------

async fn w13(db: &Db) -> Value {
    let l = lvl(db, "EAST", "TYRE").await;
    let dup: Result<(), Fail> = db
        .transaction(async |_tx| {
            Item::new()
                .set(Item::sku, "BIKE")
                .set(Item::name, "Dup")
                .set(Item::unit_cost, Decimal::new(100, 2))
                .set(Item::active, true)
                .insert()
                .await?;
            Ok(())
        })
        .await;
    let no_item: Result<(), Fail> = db
        .transaction(async |_tx| {
            StockLevel::new()
                .set(StockLevel::warehouse_id, l.warehouse_id)
                .set(StockLevel::item_id, 9999)
                .set(StockLevel::on_hand, 0)
                .set(StockLevel::reserved, 0)
                .insert()
                .await?;
            Ok(())
        })
        .await;
    let over: Result<(), Fail> = db
        .transaction(async |_tx| {
            l.clone()
                .change()
                .set(StockLevel::reserved, l.on_hand + 1)
                .update()
                .await?;
            Ok(())
        })
        .await;
    let zero_qty: Result<(), Fail> = db
        .transaction(async |_tx| {
            Reservation::new()
                .set(Reservation::warehouse_id, l.warehouse_id)
                .set(Reservation::item_id, l.item_id)
                .set(Reservation::qty, 0)
                .set(Reservation::status, "active")
                .insert()
                .await?;
            Ok(())
        })
        .await;
    let bad_kind: Result<(), Fail> = db
        .transaction(async |_tx| {
            StockMove::new()
                .set(StockMove::warehouse_id, l.warehouse_id)
                .set(StockMove::item_id, l.item_id)
                .set(StockMove::delta, 1)
                .set(StockMove::kind, "theft")
                .insert()
                .await?;
            Ok(())
        })
        .await;
    let zero_delta: Result<(), Fail> = db
        .transaction(async |_tx| {
            StockMove::new()
                .set(StockMove::warehouse_id, l.warehouse_id)
                .set(StockMove::item_id, l.item_id)
                .set(StockMove::delta, 0)
                .set(StockMove::kind, "adjust")
                .insert()
                .await?;
            Ok(())
        })
        .await;
    json!({
        "dup_sku": dup.err().map(|f| f.0),
        "missing_item": no_item.err().map(|f| f.0),
        "reserved_over_on_hand": over.err().map(|f| f.0),
        "zero_qty": zero_qty.err().map(|f| f.0),
        "bad_kind": bad_kind.err().map(|f| f.0),
        "zero_delta": zero_delta.err().map(|f| f.0),
    })
}

async fn w14(db: &Db) -> Value {
    let empty = wh(db, "NORTH").await;
    let east = wh(db, "EAST").await;
    let gone: Result<u64, Fail> = db
        .transaction(async |_tx| {
            // give the empty warehouse a level so the cascade has something to remove
            let it = Item::filter(Item::sku.eq("BELL")).sole().await?;
            StockLevel::new()
                .set(StockLevel::warehouse_id, *empty.id.get())
                .set(StockLevel::item_id, *it.id.get())
                .set(StockLevel::on_hand, 0)
                .set(StockLevel::reserved, 0)
                .insert()
                .await?;
            let n = Warehouse::filter(Warehouse::id.eq(empty.id))
                .delete_all()
                .await?;
            Ok(n)
        })
        .await;
    let blocked: Result<u64, Fail> = db
        .transaction(async |_tx| {
            Ok(Warehouse::filter(Warehouse::id.eq(east.id))
                .delete_all()
                .await?)
        })
        .await;
    json!({
        "empty": gone.map_err(|f| f.0),
        "east": blocked.map_err(|f| f.0),
        "levels_left": StockLevel::filter(StockLevel::warehouse_id.eq(*empty.id.get())).count().await.unwrap(),
        "warehouses": Warehouse::count().await.unwrap(),
    })
}

async fn w15(db: &Db) -> Value {
    let l = lvl(db, "EAST", "TYRE").await;
    let out: Result<(u64, i64), Fail> = db
        .transaction(async |_tx| {
            let rs = Reservation::filter(
                Reservation::warehouse_id.eq(l.warehouse_id)
                    & Reservation::item_id.eq(l.item_id)
                    & Reservation::status.eq("active"),
            );
            let qty = rs.clone().sum(Reservation::qty).await?.unwrap_or(0);
            let n = rs
                .change()
                .set(Reservation::status, "released")
                .update_all()
                .await?;
            StockLevel::filter(StockLevel::id.eq(l.id))
                .change()
                .set(StockLevel::reserved, StockLevel::reserved - qty as i32)
                .update_all()
                .await?;
            Ok((n, qty))
        })
        .await;
    match out {
        Ok((n, qty)) => {
            json!({"released": n, "qty": qty, "level": level_json(&reload(db, &l).await)})
        }
        Err(f) => err_json(f),
    }
}

async fn w16(db: &Db) -> Value {
    let wid = *wh(db, "WEST").await.id.get();
    let n = StockLevel::filter(StockLevel::warehouse_id.eq(wid))
        .order((StockLevel::on_hand, StockLevel::id))
        .limit(3)
        .change()
        .set(StockLevel::on_hand, StockLevel::on_hand + 10)
        .update_all()
        .await
        .unwrap();
    let low: Vec<(i64, i32)> = StockLevel::filter(StockLevel::warehouse_id.eq(wid))
        .order((StockLevel::on_hand, StockLevel::id))
        .limit(5)
        .select((StockLevel::item_id, StockLevel::on_hand))
        .all()
        .await
        .unwrap();
    json!({"updated": n, "lowest": low})
}

// ------------------------------------------------------------------------------------------
// W17-W20: windows, savepoints, shapes
// ------------------------------------------------------------------------------------------

async fn w17(db: &Db) -> Value {
    let l = lvl(db, "EAST", "SPOKE").await;
    db.transaction(async |_tx| -> Result<(), Error> {
        for (k, d) in [-30, 50, -5, -200, 10].into_iter().enumerate() {
            StockMove::new()
                .set(StockMove::warehouse_id, l.warehouse_id)
                .set(StockMove::item_id, l.item_id)
                .set(StockMove::delta, d)
                .set(StockMove::kind, "adjust")
                .set(StockMove::reference, Some(format!("win-{k}")))
                .insert()
                .await?;
        }
        Ok(())
    })
    .await
    .unwrap();
    let rows: Vec<(Option<String>, i32, Option<i64>)> = StockMove::filter(
        StockMove::warehouse_id.eq(l.warehouse_id)
            & StockMove::item_id.eq(l.item_id)
            & StockMove::reference.like("win-%"),
    )
    .select((
        StockMove::reference,
        StockMove::delta,
        sum(StockMove::delta).over(Window::new().order(StockMove::reference)),
    ))
    .order(StockMove::reference)
    .all()
    .await
    .unwrap();
    json!(rows)
}

async fn w18(db: &Db) -> Value {
    let a = lvl(db, "WEST", "TYRE").await;
    let b = lvl(db, "SOUTH", "TYRE").await;
    let out: Result<Value, Fail> = db
        .transaction(async |tx| {
            a.clone()
                .change()
                .set(StockLevel::on_hand, StockLevel::on_hand + 1)
                .update()
                .await?;
            // the inner block fails its CHECK and rolls back alone
            let inner: Result<(), Fail> = tx
                .transaction(async |_sp| {
                    let b2 = b
                        .clone()
                        .change()
                        .set(StockLevel::on_hand, StockLevel::on_hand + 1)
                        .update()
                        .await?;
                    b2.change()
                        .set(StockLevel::reserved, StockLevel::on_hand + 100)
                        .update()
                        .await?;
                    Ok(())
                })
                .await;
            Ok(json!({"inner": inner.err().map(|f| f.0)}))
        })
        .await;
    json!({
        "out": out.unwrap_or_else(err_json),
        "west": reload(db, &a).await.on_hand,
        "south": reload(db, &b).await.on_hand,
    })
}

async fn w19(_db: &Db) -> Value {
    let by_ref: Vec<Option<String>> = Reservation::query()
        .order((Reservation::order_ref.asc().nulls_last(), Reservation::id))
        .select(Reservation::order_ref)
        .all()
        .await
        .unwrap();
    let per: Vec<(i64, i64)> = StockMove::query()
        .group(StockMove::warehouse_id)
        .select((StockMove::warehouse_id, count_distinct(StockMove::item_id)))
        .order(StockMove::warehouse_id)
        .all()
        .await
        .unwrap();
    let has_active = Reservation::filter(Reservation::status.eq("fulfilled"))
        .exists()
        .await
        .unwrap();
    let inactive = Item::filter(Item::active.eq(false))
        .select(Item::sku)
        .all()
        .await
        .unwrap();
    json!({"refs": by_ref, "distinct_items": per, "fulfilled": has_active, "inactive": inactive})
}

async fn w20(db: &Db) -> Value {
    // two transfers in opposite directions at once, rows locked in key order: no deadlock, totals hold
    let a = lvl(db, "EAST", "BOLT").await;
    let b = lvl(db, "WEST", "BOLT").await;
    let (lo, hi) = if a.id.get() < b.id.get() {
        (a.clone(), b.clone())
    } else {
        (b.clone(), a.clone())
    };
    let gate = std::sync::Arc::new(tokio::sync::Barrier::new(2));
    let local = tokio::task::LocalSet::new();
    let mut hs = Vec::new();
    for (src, dst, n) in [(a.clone(), b.clone(), 4), (b.clone(), a.clone(), 9)] {
        let (db, gate, lo, hi) = (db.clone(), gate.clone(), lo.clone(), hi.clone());
        hs.push(local.spawn_local(async move {
            gate.wait().await;
            let mut tries = 0;
            loop {
                let out: Result<(), Error> = db
                    .transaction_with(loco_orm::TxOptions::new(), async |tx| {
                        for id in [lo.id, hi.id] {
                            StockLevel::filter(StockLevel::id.eq(id))
                                .lock()
                                .one()
                                .on(tx)
                                .await?;
                        }
                        StockLevel::filter(StockLevel::id.eq(src.id))
                            .change()
                            .set(StockLevel::on_hand, StockLevel::on_hand - n)
                            .update_all()
                            .on(tx)
                            .await?;
                        StockLevel::filter(StockLevel::id.eq(dst.id))
                            .change()
                            .set(StockLevel::on_hand, StockLevel::on_hand + n)
                            .update_all()
                            .on(tx)
                            .await?;
                        Ok(())
                    })
                    .await;
                match out {
                    Ok(()) => return "ok".to_string(),
                    Err(e) if is_busy(&e) && tries < 8 => tries += 1,
                    Err(e) => return e.label().to_string(),
                }
            }
        }));
    }
    let outs: Vec<String> = local
        .run_until(async {
            let mut v = Vec::new();
            for h in hs {
                v.push(h.await.unwrap());
            }
            v
        })
        .await;
    let _ = Isolation::ReadCommitted;
    json!({"outcomes": outs, "east": reload(db, &a).await.on_hand, "west": reload(db, &b).await.on_hand,
           "total": reload(db, &a).await.on_hand + reload(db, &b).await.on_hand})
}
