//! Reporting steps RP01..RP16. Every step is portable.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use loco_orm::expr::{count_distinct, sum};
use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::BatchOrder;
use serde_json::{json, Value};

use crate::schema::{Customer, Item, Order, Status};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("RP01", |db| Box::pin(rp01(db))),
    ("RP02", |db| Box::pin(rp02(db))),
    ("RP03", |db| Box::pin(rp03(db))),
    ("RP04", |db| Box::pin(rp04(db))),
    ("RP05", |db| Box::pin(rp05(db))),
    ("RP06", |db| Box::pin(rp06(db))),
    ("RP07", |db| Box::pin(rp07(db))),
    ("RP08", |db| Box::pin(rp08(db))),
    ("RP09", |db| Box::pin(rp09(db))),
    ("RP10", |db| Box::pin(rp10(db))),
    ("RP11", |db| Box::pin(rp11(db))),
    ("RP12", |db| Box::pin(rp12(db))),
    ("RP13", |db| Box::pin(rp13(db))),
    ("RP14", |db| Box::pin(rp14(db))),
    ("RP15", |db| Box::pin(rp15(db))),
    ("RP16", |db| Box::pin(rp16(db))),
];

fn status_s(s: &Status) -> &'static str {
    match s {
        Status::Open => "open",
        Status::Paid => "paid",
        Status::Shipped => "shipped",
        Status::Void => "void",
    }
}

fn cids(v: &[Customer]) -> Vec<i64> {
    v.iter().map(|c| c.id.into_inner()).collect()
}

fn oids(v: &[Order]) -> Vec<i64> {
    v.iter().map(|o| o.id.into_inner()).collect()
}

async fn orders(_db: &Db, q: Query<Order, Order>) -> Vec<i64> {
    oids(&q.order(Order::id).all().await.unwrap())
}

/// RP01: IN subquery.
async fn rp01(_db: &Db) -> Value {
    let big = Order::filter(Order::total.gt(200)).select(Order::customer_id);
    let rows = Customer::filter(Customer::id.in_query(big))
        .order(Customer::id)
        .all()
        .await
        .unwrap();
    json!(cids(&rows))
}

/// RP02: NOT IN subquery.
async fn rp02(_db: &Db) -> Value {
    let rows =
        Customer::filter(Customer::id.not_in_query(Order::query().select(Order::customer_id)))
            .order(Customer::id)
            .all()
            .await
            .unwrap();
    json!(cids(&rows))
}

/// RP03: EXISTS and NOT EXISTS.
async fn rp03(_db: &Db) -> Value {
    let shipped = || {
        Order::query()
            .correlate::<Customer>()
            .filter(Order::customer_id.eq(Customer::id) & Order::status.eq(Status::Shipped))
    };
    let with = Customer::filter(exists(shipped()))
        .order(Customer::id)
        .all()
        .await
        .unwrap();
    let without = Customer::filter(not_exists(shipped()))
        .order(Customer::id)
        .all()
        .await
        .unwrap();
    json!({"with": cids(&with), "without": cids(&without)})
}

/// RP04: read orders from a subquery.
async fn rp04(_db: &Db) -> Value {
    let q = || {
        Order::filter(Order::status.eq(Status::Paid))
            .from_query(Order::filter(Order::total.gt(100)))
    };
    let ids = oids(&q().order(Order::id).all().await.unwrap());
    let n = q().count().await.unwrap();
    let total: Option<i64> = q().sum(Order::total).await.unwrap();
    json!({"ids": ids, "count": n, "sum": total})
}

/// RP05: or of two relations.
async fn rp05(db: &Db) -> Value {
    let a = Order::filter(Order::status.eq(Status::Paid));
    let b = Order::filter(Order::total.ge(300));
    let either = orders(db, a.clone().or(b.clone())).await;
    let neither_open = orders(
        db,
        Order::filter(Order::customer_id.eq(Id::<Customer>::new(1)))
            .or(Order::filter(Order::day.lt(4))),
    )
    .await;
    json!({"paid_or_300": either, "c1_or_early": neither_open})
}

/// RP06: not of an and.
async fn rp06(db: &Db) -> Value {
    let pair = Order::status.eq(Status::Void) & Order::total.gt(100);
    let not_pair = orders(db, Order::filter(!pair)).await;
    let not_void = orders(db, Order::filter(!Order::status.eq(Status::Void))).await;
    let not_in = orders(
        db,
        Order::filter(!Order::status.in_list([Status::Void, Status::Open])),
    )
    .await;
    json!({"not_void_and_big": not_pair, "not_void": not_void, "not_void_open": not_in})
}

/// RP07: merge and rewhere.
async fn rp07(db: &Db) -> Value {
    let later_wins = orders(
        db,
        Order::filter(Order::status.eq(Status::Paid))
            .merge(Order::filter(Order::status.eq(Status::Shipped))),
    )
    .await;
    let both = orders(
        db,
        Order::filter(Order::status.eq(Status::Paid)).merge(Order::filter(Order::total.gt(150))),
    )
    .await;
    let re = orders(
        db,
        Order::filter(Order::status.eq(Status::Paid)).rewhere(Order::status.eq(Status::Open)),
    )
    .await;
    json!({"later_wins": later_wins, "both": both, "rewhere": re})
}

/// RP08: distinct and count distinct.
async fn rp08(_db: &Db) -> Value {
    let custs: Vec<Id<Customer>> = Order::filter(Order::status.eq(Status::Paid))
        .distinct()
        .select(Order::customer_id)
        .order(Order::customer_id)
        .all()
        .await
        .unwrap();
    let per: Vec<(Status, i64, i64)> = Order::query()
        .group(Order::status)
        .select((Order::status, count(), count_distinct(Order::customer_id)))
        .order(Order::status)
        .all()
        .await
        .unwrap();
    json!({"paid_customers": custs.iter().map(|i| i.into_inner()).collect::<Vec<_>>(),
           "by_status": per.iter().map(|(s, n, d)| json!([status_s(s), n, d])).collect::<Vec<_>>()})
}

/// RP09: group by customer having.
async fn rp09(_db: &Db) -> Value {
    let rows: Vec<(Id<Customer>, i64, Option<i64>)> = Order::query()
        .group(Order::customer_id)
        .having(sum(Order::total).gt(400) & count().ge(3))
        .select((Order::customer_id, count(), sum(Order::total)))
        .order((sum(Order::total).desc(), Order::customer_id.asc()))
        .all()
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(c, n, s)| json!([c.into_inner(), n, s]))
        .collect::<Vec<_>>())
}

/// RP10: aggregates per status; item revenue through a join.
async fn rp10(_db: &Db) -> Value {
    type StatusTotals = (Status, Option<i32>, Option<i32>, Option<i64>);
    let per: Vec<StatusTotals> = Order::query()
        .group(Order::status)
        .select((
            Order::status,
            loco_orm::expr::min(Order::total),
            loco_orm::expr::max(Order::total),
            sum(Order::total),
        ))
        .order(Order::status)
        .all()
        .await
        .unwrap();
    let revenue: Vec<(Status, Option<i64>)> = Order::query()
        .joins(Order::items)
        .group(Order::status)
        .select((Order::status, sum(Item::qty * Item::price)))
        .order(Order::status)
        .all()
        .await
        .unwrap();
    json!({"per_status": per.iter().map(|(s, lo, hi, t)| json!([status_s(s), lo, hi, t])).collect::<Vec<_>>(),
           "revenue": revenue.iter().map(|(s, r)| json!([status_s(s), r])).collect::<Vec<_>>()})
}

/// RP11: find_each order and find_in_batches sizes.
async fn rp11(db: &Db) -> Value {
    let seen = Mutex::new(vec![]);
    let n = Order::filter(Order::total.gt(60))
        .batch_size(4)
        .find_each(async |o| {
            seen.lock().unwrap().push(o.id.into_inner());
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    let sizes = Mutex::new(vec![]);
    let batches = Order::query()
        .batch_size(7)
        .find_in_batches(async |rows: Vec<Order>| {
            sizes.lock().unwrap().push(rows.len());
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    json!({"each": seen.into_inner().unwrap(), "each_batches": n, "sizes": sizes.into_inner().unwrap(), "batches": batches})
}

/// RP12: in_batches with start and finish; descending.
async fn rp12(db: &Db) -> Value {
    let asc = Mutex::new(vec![]);
    Order::query()
        .batch_size(5)
        .in_batches()
        .start(Id::<Order>::new(3))
        .finish(Id::<Order>::new(18))
        .load(true)
        .each(async |b| {
            asc.lock().unwrap().push(oids(b.rows().unwrap_or(&[])));
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    let desc = Mutex::new(vec![]);
    Order::query()
        .batch_size(6)
        .in_batches()
        .order(BatchOrder::Desc)
        .load(true)
        .each(async |b| {
            desc.lock().unwrap().push(oids(b.rows().unwrap_or(&[])));
            Ok(())
        })
        .on(db)
        .await
        .unwrap();
    json!({"asc_3_18": asc.into_inner().unwrap(), "desc": desc.into_inner().unwrap()})
}

/// RP13: pluck through a join.
async fn rp13(_db: &Db) -> Value {
    let rows: Vec<(String, Id<Order>, i32)> = Order::filter(Order::total.ge(120))
        .joins(Order::customer)
        .order((Customer::name.asc(), Order::id.asc()))
        .select((Customer::name, Order::id, Order::total))
        .all()
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(n, i, t)| json!([n, i.into_inner(), t]))
        .collect::<Vec<_>>())
}

/// RP14: revenue per region (two joins, group, having).
async fn rp14(_db: &Db) -> Value {
    let rows: Vec<(String, Option<i64>, i64)> = Customer::query()
        .joins(Customer::orders)
        .joins(Order::items)
        .group(Customer::region)
        .having(sum(Item::qty * Item::price).gt(500))
        .select((
            Customer::region,
            sum(Item::qty * Item::price),
            count_distinct(Order::id),
        ))
        .order(Customer::region)
        .all()
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|(r, v, n)| json!([r, v, n]))
        .collect::<Vec<_>>())
}

/// RP15: IN over a grouped subquery, combined with or.
async fn rp15(_db: &Db) -> Value {
    let busy = Order::query()
        .group(Order::customer_id)
        .having(count().ge(3))
        .select(Order::customer_id);
    let a = Customer::filter(Customer::id.in_query(busy));
    let b = Customer::filter(Customer::tier.eq(2));
    let rows = a.or(b).order(Customer::id).all().await.unwrap();
    json!(cids(&rows))
}

/// RP16: pagination, first/last, tallies.
async fn rp16(_db: &Db) -> Value {
    let page = oids(
        &Order::query()
            .order((Order::total.desc(), Order::id.asc()))
            .limit(4)
            .offset(4)
            .all()
            .await
            .unwrap(),
    );
    let rev = oids(
        &Order::query()
            .order(Order::id)
            .reverse_order()
            .limit(3)
            .all()
            .await
            .unwrap(),
    );
    let first = Order::query()
        .order((Order::total.asc(), Order::id.asc()))
        .first()
        .await
        .unwrap()
        .map(|o| o.id.into_inner());
    let last = Order::query()
        .order((Order::total.asc(), Order::id.asc()))
        .last()
        .await
        .unwrap()
        .map(|o| o.id.into_inner());
    json!({"page": page, "reverse": rev, "first": first, "last": last,
           "customers": Customer::query().count().await.unwrap(),
           "orders": Order::query().count().await.unwrap(),
           "items": Item::query().count().await.unwrap()})
}
