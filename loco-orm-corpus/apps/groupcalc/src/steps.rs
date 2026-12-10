//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use serde_json::{json, Value};

use crate::schema::{Customer, Order, Rep};

/// Unused: every step runs on both dialects. `main` records the dialect here.
pub static PG: AtomicBool = AtomicBool::new(false);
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
];

/// W01 two grouping columns.
async fn w01(db: &Db) -> Value {
    let rows: Vec<(String, String, i64)> = Order::query()
        .group_by((Order::status, Order::channel))
        .select((Order::status, Order::channel, count()))
        .order_by((Order::status.asc(), Order::channel.asc()))
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// W02 having with aggregates: customers with more than one order and over 20000 cents.
async fn w02(db: &Db) -> Value {
    let rows: Vec<(Id<Customer>, i64, Option<i64>)> = Order::query()
        .group_by(Order::customer_id)
        .having(sum(Order::amount_cents).gt(20000))
        .having(count().gt(1))
        .select((Order::customer_id, count(), sum(Order::amount_cents)))
        .order_by(Order::customer_id.asc())
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(c, n, s)| json!([c.into_inner(), n, s]))
        .collect::<Vec<_>>())
}

/// W03 counting distinct values.
async fn w03(db: &Db) -> Value {
    let customers: i64 = Order::query()
        .select(count_distinct(Order::customer_id))
        .one(db)
        .await
        .unwrap();
    let statuses: i64 = Order::query()
        .select(count_distinct(Order::status))
        .one(db)
        .await
        .unwrap();
    let paid_customers: i64 = Order::filter(Order::status.eq("paid"))
        .select(count_distinct(Order::customer_id))
        .one(db)
        .await
        .unwrap();
    let all = Order::query().count(db).await.unwrap();
    json!({"customers": customers, "statuses": statuses, "paid_customers": paid_customers, "orders": all})
}

/// W04 sums over a join that duplicates orders (1 to 3 items each).
async fn w04(db: &Db) -> Value {
    let plain = Order::query().sum(Order::amount_cents, db).await.unwrap();
    let joined = Order::query()
        .join(Order::items)
        .sum(Order::amount_cents, db)
        .await
        .unwrap();
    let rows = Order::query().join(Order::items).count(db).await.unwrap();
    let distinct_rows = Order::query()
        .join(Order::items)
        .distinct()
        .count(db)
        .await
        .unwrap();
    json!({"plain": plain, "joined": joined, "join_rows": rows, "distinct_rows": distinct_rows})
}

/// W05 group, then order by an aggregate.
async fn w05(db: &Db) -> Value {
    let rows: Vec<(Id<Customer>, Option<i64>)> = Order::query()
        .group_by(Order::customer_id)
        .select((Order::customer_id, sum(Order::amount_cents)))
        .order_by((sum(Order::amount_cents).desc(), Order::customer_id.asc()))
        .limit(4)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .into_iter()
        .map(|(c, s)| json!([c.into_inner(), s]))
        .collect::<Vec<_>>())
}

/// W06 calculations through `has_many :orders, through: :customers`.
async fn w06(db: &Db) -> Value {
    let ann = Rep::find(Id::new(1), db).await.unwrap();
    let total = ann
        .related(Rep::orders)
        .sum(Order::amount_cents, db)
        .await
        .unwrap();
    let n = ann.related(Rep::orders).count(db).await.unwrap();
    let paid = ann
        .related(Rep::orders)
        .filter(Order::status.eq("paid"))
        .count(db)
        .await
        .unwrap();
    let per_rep: Vec<(String, i64, Option<i64>)> = Rep::query()
        .join(Rep::orders)
        .group_by(Rep::name)
        .select((Rep::name, count(), sum(Order::amount_cents)))
        .order_by(Rep::name.asc())
        .all(db)
        .await
        .unwrap();
    json!({"ann_total": total, "ann_orders": n, "ann_paid": paid, "per_rep": per_rep})
}

/// W07 plucking grouped aggregates.
async fn w07(db: &Db) -> Value {
    let rows: Vec<(String, i64, Option<i32>, Option<i32>)> = Order::query()
        .group_by(Order::status)
        .select((
            Order::status,
            count(),
            max(Order::amount_cents),
            min(Order::amount_cents),
        ))
        .order_by(Order::status.asc())
        .all(db)
        .await
        .unwrap();
    json!(rows)
}

/// W08 grouped aggregates over a join with a filter.
async fn w08(db: &Db) -> Value {
    let rows: Vec<(String, i64, Option<i32>)> = Order::query()
        .join(Order::customer)
        .filter(Customer::tier.eq("gold"))
        .group_by(Order::channel)
        .select((Order::channel, count(), max(Order::qty)))
        .order_by(Order::channel.asc())
        .all(db)
        .await
        .unwrap();
    json!(rows)
}
