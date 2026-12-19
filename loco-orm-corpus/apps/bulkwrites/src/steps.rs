//! Workload steps for the `bulkwrites` app: `update_all`, `delete_all`, `update_counters` and
//! `touch_all` with hashes, expressions, joins, order and limit; the returned row counts.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{Account, Order, Topic};

pub static PG: AtomicBool = AtomicBool::new(false);
pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("B01", |db| Box::pin(b01(db))),
    ("B02", |db| Box::pin(b02(db))),
    ("B03", |db| Box::pin(b03(db))),
    ("B04", |db| Box::pin(b04(db))),
    ("B05", |db| Box::pin(b05(db))),
    ("B06", |db| Box::pin(b06(db))),
    ("B07", |db| Box::pin(b07(db))),
    ("B08", |db| Box::pin(b08(db))),
];

fn stamp(t: Timestamp) -> String {
    t.format("%Y-%m-%d %H:%M:%S").to_string()
}

async fn accounts(db: &Db) -> Value {
    let rows = Account::query().order(Account::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|a| json!([
            a.id.into_inner(),
            a.kind,
            a.balance,
            stamp(a.updated_at),
            stamp(a.created_at)
        ]))
        .collect::<Vec<_>>())
}

async fn orders(db: &Db) -> Value {
    let rows = Order::query().order(Order::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|o| json!([
            o.id.into_inner(),
            o.account_id.into_inner(),
            o.total,
            o.status,
            stamp(o.updated_at)
        ]))
        .collect::<Vec<_>>())
}

async fn topics(db: &Db) -> Value {
    let rows = Topic::query().order(Topic::id).all(db).await.unwrap();
    json!(rows
        .iter()
        .map(|t| json!([
            t.id.into_inner(),
            t.replies_count,
            t.views,
            stamp(t.updated_at)
        ]))
        .collect::<Vec<_>>())
}

/// B01 `update_all` with a hash, an expression, both, and a filter that matches nothing.
async fn b01(db: &Db) -> Value {
    let hash = Account::filter(Account::kind.eq("std"))
        .change()
        .set(Account::kind, "standard")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let expr = Account::filter(Account::kind.eq("vip"))
        .change()
        .set(Account::balance, Account::balance + 10)
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let both = Account::filter(Account::id.le(Id::new(2)))
        .change()
        .set(Account::balance, Account::balance * 2)
        .set(Account::kind, "both")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let none = Account::filter(Account::kind.eq("missing"))
        .change()
        .set(Account::balance, 0)
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    json!({"hash": hash, "expr": expr, "both": both, "none": none, "rows": accounts(db).await})
}

/// B02 `update_all` with `order` and `limit`: the rows are named by key in a subquery.
async fn b02(db: &Db) -> Value {
    let n = Account::query()
        .order(Account::balance)
        .limit(2)
        .change()
        .set(Account::kind, "poorest")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let m = Account::filter(Account::balance.ge(0))
        .order(Account::balance.desc())
        .order(Account::id)
        .limit(1)
        .offset(1)
        .change()
        .set(Account::kind, "second richest")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    json!({"limited": n, "offset": m, "rows": accounts(db).await})
}

/// B03 `update_all` through a join: the rows of one table filtered by another.
async fn b03(db: &Db) -> Value {
    let n = Order::query()
        .joins(Order::account)
        .filter(Account::kind.eq("vip"))
        .change()
        .set(Order::status, "vip order")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let m = Order::query()
        .joins(Order::account)
        .filter(Account::kind.eq("vip"))
        .order(Order::total.desc())
        .limit(1)
        .change()
        .set(Order::total, 0)
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    json!({"joined": n, "joined_limited": m, "orders": orders(db).await})
}

/// B04 `delete_all`: a filter, order + limit, a join, and the whole table.
async fn b04(db: &Db) -> Value {
    let filtered = Order::filter(Order::status.eq("paid"))
        .delete_all(db)
        .await
        .unwrap();
    let limited = Order::query()
        .order(Order::total.desc())
        .limit(2)
        .delete_all(db)
        .await
        .unwrap();
    let joined = Order::query()
        .joins(Order::account)
        .filter(Account::kind.eq("std"))
        .delete_all(db)
        .await
        .unwrap();
    let after = orders(db).await;
    let all = Order::query().all_rows().delete_all(db).await.unwrap();
    json!({"filtered": filtered, "limited": limited, "joined": joined, "after": after, "all": all, "left": orders(db).await})
}

/// B05 `update_counters`: add, take away, touch, a missing row.
async fn b05(db: &Db) -> Value {
    let a = Topic::counters([Id::new(1)])
        .add(Topic::replies_count, 2)
        .update(db)
        .await
        .unwrap();
    let b = Topic::counters([Id::new(2)])
        .add(Topic::replies_count, -1)
        .add(Topic::views, 5)
        .update(db)
        .await
        .unwrap();
    let c = Topic::counters([Id::new(3)])
        .add(Topic::views, 1)
        .touch()
        .update(db)
        .await
        .unwrap();
    let missing = Topic::counters([Id::new(99)])
        .add(Topic::views, 1)
        .update(db)
        .await
        .unwrap();
    json!({"add": a, "two": b, "touch": c, "missing": missing, "rows": topics(db).await})
}

/// B06 `touch_all`: all rows of a relation, a named column, a given time.
async fn b06(db: &Db) -> Value {
    let a = Account::filter(Account::kind.eq("vip"))
        .change()
        .touch_all(None, db)
        .await
        .unwrap();
    let t = "2026-02-01T08:30:00Z".parse::<Timestamp>().unwrap();
    let b = Account::filter(Account::id.eq(Id::new(2)))
        .change()
        .touch_all(Some(t), db)
        .await
        .unwrap();
    let c = Account::filter(Account::kind.eq("none"))
        .change()
        .touch_all(None, db)
        .await
        .unwrap();
    json!({"vip": a, "at": b, "none": c, "rows": accounts(db).await})
}

/// B07 the returned counts: a write that changes nothing still counts the rows it matched.
async fn b07(db: &Db) -> Value {
    let same = Account::filter(Account::id.le(Id::new(3)))
        .change()
        .set(Account::kind, "same")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let again = Account::filter(Account::id.le(Id::new(3)))
        .change()
        .set(Account::kind, "same")
        .no_touch()
        .update_all(db)
        .await
        .unwrap();
    let del = Order::filter(Order::id.ge(Id::new(1000)))
        .delete_all(db)
        .await
        .unwrap();
    json!({"first": same, "again": again, "delete_none": del})
}

/// B08 `update_all` without `no_touch()`: Loco stamps `updated_at`, Rails'"'"' bare `UPDATE` does not
/// (`relation.rb:602-642`). Pending the coordinator's ruling; the other steps use `no_touch()`.
async fn b08(db: &Db) -> Value {
    let n = Topic::filter(Topic::id.eq(Id::new(1)))
        .change()
        .set(Topic::views, 7)
        .update_all(db)
        .await
        .unwrap();
    json!({"count": n, "rows": topics(db).await})
}
