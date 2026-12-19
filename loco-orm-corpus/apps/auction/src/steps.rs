//! Workload steps. Typed steps A01..A10 and racer steps R01..R03 (SPEC 4).

use std::future::Future;
use std::pin::Pin;

use chrono::NaiveDateTime;
use loco_orm::error::Error;
use loco_orm::prelude::*;
use loco_orm::Dialect;
use serde_json::{json, Value};

use crate::schema::{Auction, Bid, User, Watching};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("A01", |db| Box::pin(a01(db))),
    ("A02", |db| Box::pin(a02(db))),
    ("A03", |db| Box::pin(a03(db))),
    ("A04", |db| Box::pin(a04(db))),
    ("A05", |db| Box::pin(a05(db))),
    ("A06", |db| Box::pin(a06(db))),
    ("A07", |db| Box::pin(a07(db))),
    ("A08", |db| Box::pin(a08(db))),
    ("A09", |db| Box::pin(a09(db))),
    ("A10", |db| Box::pin(a10(db))),
    ("R01", |db| Box::pin(r01(db))),
    ("R02", |db| Box::pin(r02(db))),
    ("R03", |db| Box::pin(r03(db))),
];

fn now() -> NaiveDateTime {
    NaiveDateTime::parse_from_str("2026-03-01 12:00:00", "%Y-%m-%d %H:%M:%S").unwrap()
}

fn ids(v: &[Auction]) -> Vec<i64> {
    v.iter().map(|a| *a.id.get()).collect()
}

/// A01 open_listing: open auctions still running, soonest ending first.
async fn a01(db: &Db) -> Value {
    let v = Auction::filter(Auction::status.eq("open".to_string()))
        .filter(Auction::ends_at.gt(now()))
        .order(Auction::ends_at)
        .order(Auction::id)
        .all(db)
        .await
        .unwrap();
    json!({"ids": ids(&v)})
}

/// A02 due: open auctions whose end time is at or before NOW.
async fn a02(db: &Db) -> Value {
    let v = Auction::filter(Auction::status.eq("open".to_string()))
        .filter(Auction::ends_at.le(now()))
        .order(Auction::id)
        .all(db)
        .await
        .unwrap();
    json!({"ids": ids(&v)})
}

/// Close one due auction: sold when the reserve is met (no reserve: any bid), else unsold.
async fn close_one(tx: &impl loco_orm::Primary, a: Auction) -> loco_orm::Result<&'static str> {
    let met = match a.reserve_price_cents {
        Some(r) => a.current_price_cents >= r && a.bids_count > 0,
        None => a.bids_count > 0,
    };
    let status = if met { "sold" } else { "unsold" };
    a.change()
        .set(Auction::status, status.to_string())
        .update(tx)
        .await?;
    Ok(status)
}

/// A03 close_due: the auto-close sweep, one transaction.
async fn a03(db: &Db) -> Value {
    let out = db
        .transaction(async |tx| -> loco_orm::Result<Vec<Value>> {
            let due = Auction::filter(Auction::status.eq("open".to_string()))
                .filter(Auction::ends_at.le(now()))
                .order(Auction::id)
                .all(tx)
                .await?;
            let mut out = Vec::new();
            for a in due {
                let id = *a.id.get();
                out.push(json!({"id": id, "status": close_one(tx, a).await?}));
            }
            Ok(out)
        })
        .await
        .unwrap();
    let mut counts = serde_json::Map::new();
    for s in ["open", "sold", "unsold"] {
        let n = Auction::filter(Auction::status.eq(s.to_string()))
            .count(db)
            .await
            .unwrap();
        counts.insert(s.into(), json!(n));
    }
    json!({"closed": out, "counts": counts})
}

enum Placed {
    Ok,
    TooLow,
    Closed,
}

/// Place a bid under optimistic locking: the auction update carries the `lock_version` read at
/// the start, the bid insert moves the counter cache.
async fn place_optimistic(
    db: &Db,
    auction: i64,
    bidder: i64,
    amount: i64,
) -> loco_orm::Result<Placed> {
    db.transaction(async |tx| -> loco_orm::Result<Placed> {
        let a = Auction::find(Id::new(auction), tx).await?;
        if a.status != "open" || a.ends_at <= now() {
            return Ok(Placed::Closed);
        }
        if amount <= a.current_price_cents {
            return Ok(Placed::TooLow);
        }
        a.change()
            .set(Auction::current_price_cents, amount)
            .set(Auction::high_bidder_id, Some(Id::new(bidder)))
            .update(tx)
            .await?;
        Bid::new()
            .set(Bid::auction_id, Id::new(auction))
            .set(Bid::bidder_id, Id::new(bidder))
            .set(Bid::amount_cents, amount)
            .create(tx)
            .await?;
        Ok(Placed::Ok)
    })
    .await
}

/// Place a bid holding `SELECT .. FOR UPDATE` on the auction row (Rails `Auction.lock.find`).
async fn place_locked(db: &Db, auction: i64, bidder: i64, amount: i64) -> loco_orm::Result<Placed> {
    db.transaction(async |tx| -> loco_orm::Result<Placed> {
        let a = Auction::filter(Auction::id.eq(Id::new(auction)))
            .lock()
            .one(tx)
            .await?;
        if a.status != "open" || a.ends_at <= now() {
            return Ok(Placed::Closed);
        }
        if amount <= a.current_price_cents {
            return Ok(Placed::TooLow);
        }
        a.change()
            .set(Auction::current_price_cents, amount)
            .set(Auction::high_bidder_id, Some(Id::new(bidder)))
            .update(tx)
            .await?;
        Bid::new()
            .set(Bid::auction_id, Id::new(auction))
            .set(Bid::bidder_id, Id::new(bidder))
            .set(Bid::amount_cents, amount)
            .create(tx)
            .await?;
        Ok(Placed::Ok)
    })
    .await
}

fn label(r: &loco_orm::Result<Placed>) -> Value {
    match r {
        Ok(Placed::Ok) => json!("placed"),
        Ok(Placed::TooLow) => json!("too_low"),
        Ok(Placed::Closed) => json!("closed"),
        Err(e) => json!({"error": e.label()}),
    }
}

async fn state(db: &Db, id: i64) -> Value {
    let a = Auction::find(Id::new(id), db).await.unwrap();
    json!({"price": a.current_price_cents, "high_bidder": a.high_bidder_id.as_ref().map(|b| *b.get()),
        "bids_count": a.bids_count, "lock_version": a.lock_version, "status": a.status})
}

/// A04 sequential bids: ok, too low, equal, closed.
async fn a04(db: &Db) -> Value {
    let before = state(db, 7).await;
    let r1 = place_optimistic(db, 7, 4, 9000).await;
    let r2 = place_optimistic(db, 7, 5, 8000).await;
    let r3 = place_optimistic(db, 7, 5, 9000).await;
    let r4 = place_optimistic(db, 3, 5, 99_000).await;
    json!({"before": before, "results": [label(&r1), label(&r2), label(&r3), label(&r4)],
        "after": state(db, 7).await})
}

/// A05 stale bid: two readers of the same auction, the second writer loses.
async fn a05(db: &Db) -> Value {
    let a1 = Auction::find(Id::new(8), db).await.unwrap();
    let a2 = Auction::find(Id::new(8), db).await.unwrap();
    let r1 = a1
        .change()
        .set(Auction::title, "lot 8 (relisted)".to_string())
        .update(db)
        .await;
    let r2 = a2
        .change()
        .set(Auction::title, "lot 8 (other)".to_string())
        .update(db)
        .await;
    let l = |r: &loco_orm::Result<Auction>| match r {
        Ok(_) => json!("ok"),
        Err(e) => json!({"error": e.label()}),
    };
    json!({"first": l(&r1), "second": l(&r2), "after": state(db, 8).await})
}

/// A06 watchers: through listing, add and remove a watcher, the counter cache follows.
async fn a06(db: &Db) -> Value {
    let a = Auction::filter(Auction::id.eq(Id::new(9)))
        .includes(Auction::watchers.order(User::id))
        .sole(db)
        .await
        .unwrap();
    let before = (
        a.watchers().iter().map(|u| *u.id.get()).collect::<Vec<_>>(),
        a.watchers_count,
    );
    Watching::new()
        .set(Watching::auction_id, Id::new(9))
        .set(Watching::user_id, Id::new(1))
        .create(db)
        .await
        .unwrap();
    let mid = Auction::find(Id::new(9), db).await.unwrap().watchers_count;
    Watching::find((Id::new(9), Id::new(1)), db)
        .await
        .unwrap()
        .destroy(db)
        .await
        .unwrap();
    let a = Auction::filter(Auction::id.eq(Id::new(9)))
        .includes(Auction::watchers.order(User::id))
        .sole(db)
        .await
        .unwrap();
    json!({"before": before, "after_add": mid, "after_remove": (a.watchers().iter().map(|u| *u.id.get()).collect::<Vec<_>>(), a.watchers_count)})
}

/// A07 reset_counters: drift the cache by hand, then reset it from the rows.
async fn a07(db: &Db) -> Value {
    Auction::counters([Id::new(10)])
        .add(Auction::bids_count, 40)
        .update(db)
        .await
        .unwrap();
    let drifted = Auction::find(Id::new(10), db).await.unwrap().bids_count;
    Auction::counters([Id::new(10)])
        .reset(Auction::bids)
        .update(db)
        .await
        .unwrap();
    let a = Auction::find(Id::new(10), db).await.unwrap();
    let real = Bid::filter(Bid::auction_id.eq(Id::new(10)))
        .count(db)
        .await
        .unwrap();
    json!({"drifted": drifted, "reset": a.bids_count, "real": real})
}

/// A08 top bids per auction (window-free): highest bid and bidder for auctions 1..4.
async fn a08(db: &Db) -> Value {
    let mut out = Vec::new();
    for id in 1..=4 {
        let top = Bid::filter(Bid::auction_id.eq(Id::new(id)))
            .order(Bid::amount_cents.desc())
            .first(db)
            .await
            .unwrap();
        out.push(
            json!({"auction": id, "top": top.map(|b| json!([*b.bidder_id.get(), b.amount_cents]))}),
        );
    }
    Value::Array(out)
}

/// A09 user bid counts: counter cache on users is not declared, so count rows.
async fn a09(db: &Db) -> Value {
    let mut out = Vec::new();
    for u in 4..=8 {
        let n = Bid::filter(Bid::bidder_id.eq(Id::new(u)))
            .count(db)
            .await
            .unwrap();
        let col = User::find(Id::new(u), db).await.unwrap().bids_count;
        out.push(json!({"user": u, "bids": n, "cached": col}));
    }
    Value::Array(out)
}

/// A10 destroy bid: counter cache decrements with the delete.
async fn a10(db: &Db) -> Value {
    let b = Bid::filter(Bid::auction_id.eq(Id::new(11)))
        .order(Bid::id)
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let before = Auction::find(Id::new(11), db).await.unwrap().bids_count;
    b.destroy(db).await.unwrap();
    let after = Auction::find(Id::new(11), db).await.unwrap().bids_count;
    json!({"before": before, "after": after})
}

async fn race<T, F, Fut>(n: usize, f: F) -> Vec<T>
where
    T: Send + 'static,
    F: Fn(usize, std::sync::Arc<tokio::sync::Barrier>) -> Fut,
    Fut: Future<Output = T> + Send + 'static,
{
    let barrier = std::sync::Arc::new(tokio::sync::Barrier::new(n));
    let handles: Vec<_> = (0..n)
        .map(|k| tokio::spawn(f(k, barrier.clone())))
        .collect();
    let mut out = Vec::new();
    for h in handles {
        out.push(h.await.unwrap());
    }
    out
}

async fn retry_bid(db: &Db, locked: bool, auction: i64, bidder: i64, amount: i64) -> &'static str {
    for _ in 0..60 {
        let r = if locked {
            place_locked(db, auction, bidder, amount).await
        } else {
            place_optimistic(db, auction, bidder, amount).await
        };
        match r {
            Ok(Placed::Ok) => return "placed",
            Ok(Placed::TooLow) => return "too_low",
            Ok(Placed::Closed) => return "closed",
            Err(Error::Stale { .. }) => {}
            Err(e) if e.is_retryable() => {}
            // The unique (auction, amount) index: a same-amount twin won.
            Err(e) if e.label() == "unique_violation" => return "too_low",
            Err(e) => panic!("{e}"),
        }
    }
    "gave_up"
}

/// Shared assertions of the racers: the winner is the highest amount, every counter agrees.
async fn settle(db: &Db, auction: i64, results: &[&'static str], top: i64) -> Value {
    let a = Auction::find(Id::new(auction), db).await.unwrap();
    let rows = Bid::filter(Bid::auction_id.eq(Id::new(auction)))
        .count(db)
        .await
        .unwrap();
    let max = Bid::filter(Bid::auction_id.eq(Id::new(auction)))
        .order(Bid::amount_cents.desc())
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let placed = results.iter().filter(|r| **r == "placed").count();
    json!({"price_is_top": a.current_price_cents == top && max.amount_cents == top,
        "high_bidder_matches": a.high_bidder_id == Some(max.bidder_id),
        "counter_matches_rows": i64::from(a.bids_count) == rows,
        "gave_up": results.iter().filter(|r| **r == "gave_up").count(),
        "placed_equals_new_rows": placed as i64 == rows - i64::from(auction_seed_bids(auction))})
}

fn auction_seed_bids(auction: i64) -> i32 {
    (auction % 4 + 1) as i32
}

/// R01 optimistic race: 16 bidders, distinct amounts, `lock_version` retries.
async fn r01(db: &Db) -> Value {
    let res = race(16, |k, barrier| {
        let db = db.clone();
        async move {
            barrier.wait().await;
            retry_bid(&db, false, 12, 4 + (k as i64 % 5), 20_000 + 100 * k as i64).await
        }
    })
    .await;
    settle(db, 12, &res, 20_000 + 100 * 15).await
}

/// R02 locked race: the same under `FOR UPDATE` (PostgreSQL row lock; SQLite serialises writers).
async fn r02(db: &Db) -> Value {
    let res = race(16, |k, barrier| {
        let db = db.clone();
        async move {
            barrier.wait().await;
            retry_bid(&db, true, 10, 4 + (k as i64 % 5), 30_000 + 100 * k as i64).await
        }
    })
    .await;
    let mut v = settle(db, 10, &res, 30_000 + 100 * 15).await;
    v["dialect"] = json!(if db.dialect() == Dialect::Postgres {
        "pg"
    } else {
        "sqlite"
    });
    v
}

/// R03 watch race: 8 users watch one auction, the counter cache and join rows agree.
async fn r03(db: &Db) -> Value {
    let res = race(8, |k, barrier| {
        let db = db.clone();
        async move {
            barrier.wait().await;
            for _ in 0..30 {
                let r = db
                    .transaction(async |tx| -> loco_orm::Result<()> {
                        Watching::new()
                            .set(Watching::auction_id, Id::new(5))
                            .set(Watching::user_id, Id::new(k as i64 + 1))
                            .create(tx)
                            .await?;
                        Ok(())
                    })
                    .await;
                match r {
                    Ok(()) => return "watching",
                    Err(e) if e.is_retryable() || matches!(e, Error::Stale { .. }) => {}
                    Err(e) if e.label() == "unique_violation" => return "already",
                    Err(e) => panic!("{e}"),
                }
            }
            "gave_up"
        }
    })
    .await;
    let a = Auction::find(Id::new(5), db).await.unwrap();
    let rows = Watching::filter(Watching::auction_id.eq(Id::new(5)))
        .count(db)
        .await
        .unwrap();
    json!({"watching": res.iter().filter(|r| **r == "watching").count(),
        "already": res.iter().filter(|r| **r == "already").count(),
        "gave_up": res.iter().filter(|r| **r == "gave_up").count(),
        "counter_matches_rows": i64::from(a.watchers_count) == rows, "rows": rows})
}
