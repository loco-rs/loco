//! Workload steps C01..C12. Each result is printed as `[Rails class, value]`, the class taken
//! from the Rust type the call returns.

use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::{
    avg, avg_decimal, avg_distinct_decimal, coalesce, count, count_distinct, count_of, length, max,
    min, sum, upper,
};
use loco_orm::prelude::*;
use serde_json::{json, Value};

use crate::schema::{LineItem, Order, Product};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "C01" => c01, "C02" => c02, "C03" => c03, "C04" => c04, "C05" => c05, "C06" => c06,
    "C07" => c07, "C08" => c08, "C09" => c09, "C10" => c10, "C11" => c11, "C12" => c12,
}

/// A result as `[Rails class, value]`.
trait Out {
    fn out(&self) -> Value;
}
impl Out for i64 {
    fn out(&self) -> Value {
        json!(["Integer", self])
    }
}
impl Out for i32 {
    fn out(&self) -> Value {
        json!(["Integer", self])
    }
}
impl Out for Decimal {
    fn out(&self) -> Value {
        json!(["BigDecimal", format!("{:.4}", self.round_dp(4))])
    }
}
impl Out for f64 {
    fn out(&self) -> Value {
        json!(["Float", (self * 1e6).round() / 1e6])
    }
}
impl Out for Date {
    fn out(&self) -> Value {
        json!(["Date", self.format("%Y-%m-%d").to_string()])
    }
}
impl Out for Timestamp {
    fn out(&self) -> Value {
        json!(["Time", self.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()])
    }
}
impl Out for String {
    fn out(&self) -> Value {
        json!(["String", self])
    }
}
impl<T: Out> Out for Option<T> {
    fn out(&self) -> Value {
        self.as_ref()
            .map_or_else(|| json!(["NilClass", null]), Out::out)
    }
}

fn o<T: Out>(v: T) -> Value {
    v.out()
}

/// Rails' `sum` of no rows is zero of the column's type, not nil.
fn zero<T: Default>(v: Option<T>) -> T {
    v.unwrap_or_default()
}

/// Grouped rows: `[[key parts..], result]` sorted by the keys' text.
fn grouped(mut rows: Vec<(Vec<Value>, Value)>) -> Value {
    rows.sort_by_key(|(k, _)| {
        k.iter()
            .map(|p| {
                if p.is_null() {
                    String::new()
                } else {
                    p.as_str().map_or_else(|| p.to_string(), str::to_owned)
                }
            })
            .collect::<Vec<_>>()
    });
    json!(rows
        .into_iter()
        .map(|(k, v)| json!([k, v]))
        .collect::<Vec<_>>())
}

fn key<T: serde::Serialize>(v: &T) -> Value {
    json!(v)
}

async fn c01(db: &Db) -> Value {
    let none = || Product::filter(Product::id.lt(Id::new(0)));
    json!({
        "count": Product::query().count(db).await.unwrap(),
        "all": Product::query().count(db).await.unwrap(),
        "qty": Product::query().select(count_of(Product::qty)).first(db).await.unwrap(),
        "price": Product::query().select(count_of(Product::price)).first(db).await.unwrap(),
        "distinct_category": Product::query().select(count_distinct(Product::category)).first(db).await.unwrap(),
        "category": Product::query().select(count_of(Product::category)).first(db).await.unwrap(),
        "active_qty": Product::filter(Product::active.eq(true)).select(count_of(Product::qty)).first(db).await.unwrap(),
        "limit": Product::query().limit(3).count(db).await.unwrap(),
        "select_qty": Product::query().select(count_of(Product::qty)).first(db).await.unwrap(),
        "select_distinct": Product::query().select(count_distinct(Product::category)).first(db).await.unwrap(),
        "none": none().count(db).await.unwrap(),
        "distinct_active": Product::query().select(count_distinct(Product::active)).first(db).await.unwrap(),
    })
}

async fn c02(db: &Db) -> Value {
    json!({
        "qty": o(zero(Product::query().sum(Product::qty, db).await.unwrap())),
        "price": o(zero(Product::query().sum(Product::price, db).await.unwrap())),
        "weight": o(zero(Product::query().sum(Product::weight, db).await.unwrap())),
        "big": o(zero(Product::query().sum(Product::big, db).await.unwrap())),
        "expr": o(zero(Product::query().sum(Product::qty * 2, db).await.unwrap())),
        "where": o(zero(Product::filter(Product::category.eq("office")).sum(Product::price, db).await.unwrap())),
    })
}

async fn c03(db: &Db) -> Value {
    json!({
        "qty": o(Product::query().select(avg_decimal(Product::qty)).first(db).await.unwrap().flatten()),
        "price": o(Product::query().select(avg_decimal(Product::price)).first(db).await.unwrap().flatten()),
        "weight": o(Product::query().average(Product::weight, db).await.unwrap()),
        "big": o(Product::query().select(avg_decimal(Product::big)).first(db).await.unwrap().flatten()),
        "office_qty": o(Product::filter(Product::category.eq("office")).select(avg_decimal(Product::qty)).first(db).await.unwrap().flatten()),
    })
}

async fn c04(db: &Db) -> Value {
    let q = || Product::query();
    json!({
        "min_qty": o(q().minimum(Product::qty, db).await.unwrap()), "max_qty": o(q().maximum(Product::qty, db).await.unwrap()),
        "min_price": o(q().minimum(Product::price, db).await.unwrap()), "max_price": o(q().maximum(Product::price, db).await.unwrap()),
        "min_weight": o(q().minimum(Product::weight, db).await.unwrap()), "max_weight": o(q().maximum(Product::weight, db).await.unwrap()),
        "min_big": o(q().minimum(Product::big, db).await.unwrap()), "max_big": o(q().maximum(Product::big, db).await.unwrap()),
        "min_shipped_on": o(q().minimum(Product::shipped_on, db).await.unwrap()), "max_shipped_on": o(q().maximum(Product::shipped_on, db).await.unwrap()),
        "min_seen_at": o(q().minimum(Product::seen_at, db).await.unwrap()), "max_seen_at": o(q().maximum(Product::seen_at, db).await.unwrap()),
        "min_name": o(q().minimum(Product::name, db).await.unwrap()), "max_name": o(q().maximum(Product::name, db).await.unwrap()),
    })
}

async fn c05(db: &Db) -> Value {
    let g = || Product::query().group(Product::category);
    json!({
        "count": grouped(g().select((Product::category, count())).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "count_all": grouped(g().select((Product::category, count())).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "count_qty": grouped(g().select((Product::category, count_of(Product::qty))).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "distinct_name": grouped(g().select((Product::category, count_distinct(Product::name))).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "sum_qty": grouped(g().select((Product::category, sum(Product::qty))).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(zero(n)))).collect()),
        "avg_price": grouped(g().select((Product::category, avg_decimal(Product::price))).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "min_shipped": grouped(g().select((Product::category, min(Product::shipped_on))).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "max_weight": grouped(g().select((Product::category, max(Product::weight))).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
    })
}

async fn c06(db: &Db) -> Value {
    let g = || Product::query().group((Product::category, Product::active));
    json!({
        "count": grouped(g().select((Product::category, Product::active, count())).all(db).await.unwrap().into_iter().map(|(c, a, n)| (vec![key(&c), key(&a)], o(n))).collect()),
        "sum": grouped(g().select((Product::category, Product::active, sum(Product::qty))).all(db).await.unwrap().into_iter().map(|(c, a, n)| (vec![key(&c), key(&a)], o(zero(n)))).collect()),
        "avg": grouped(g().select((Product::category, Product::active, avg(Product::weight))).all(db).await.unwrap().into_iter().map(|(c, a, n)| (vec![key(&c), key(&a)], o(n))).collect()),
        "date_key": grouped(Product::query().group((Product::shipped_on, Product::active)).select((Product::shipped_on, Product::active, count())).all(db).await.unwrap().into_iter().map(|(d, a, n)| (vec![key(&d.map(|d| d.format("%Y-%m-%d").to_string())), key(&a)], o(n))).collect()),
        "where": grouped(Product::filter(Product::qty.is_not_null()).group((Product::active, Product::category)).select((Product::active, Product::category, max(Product::qty))).all(db).await.unwrap().into_iter().map(|(a, c, n)| (vec![key(&a), key(&c)], o(n))).collect()),
    })
}

async fn c07(db: &Db) -> Value {
    let by_region = Order::query()
        .joins(Order::line_items)
        .group(Order::region)
        .select((Order::region, sum(LineItem::qty)))
        .all(db)
        .await
        .unwrap();
    let two = Order::query()
        .joins(Order::line_items)
        .joins(LineItem::product)
        .group((Order::region, Product::category))
        .select((Order::region, Product::category, sum(LineItem::qty)))
        .all(db)
        .await
        .unwrap();
    let avg_cat = LineItem::query()
        .joins(LineItem::product)
        .group(Product::category)
        .select((Product::category, avg_decimal(LineItem::qty)))
        .all(db)
        .await
        .unwrap();
    let left = Order::query()
        .left_joins(Order::line_items)
        .group(Order::customer)
        .select((Order::customer, count_of(LineItem::id)))
        .all(db)
        .await
        .unwrap();
    let distinct = Order::query()
        .joins(Order::line_items)
        .group(Order::region)
        .select((Order::region, count_distinct(LineItem::product_id)))
        .all(db)
        .await
        .unwrap();
    json!({
        "sum_by_region": grouped(by_region.into_iter().map(|(r, n)| (vec![key(&r)], o(zero(n)))).collect()),
        "count": Order::query().joins(Order::line_items).count(db).await.unwrap(),
        "two_keys": grouped(two.into_iter().map(|(r, c, n)| (vec![key(&r), key(&c)], o(zero(n)))).collect()),
        "avg_by_category": grouped(avg_cat.into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "left": grouped(left.into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "distinct_products": grouped(distinct.into_iter().map(|(r, n)| (vec![key(&r)], o(n))).collect()),
    })
}

async fn c08(db: &Db) -> Value {
    let count_rows = Product::query()
        .group(Product::category)
        .having(count().gt(1))
        .select((Product::category, count()))
        .all(db)
        .await
        .unwrap();
    let sums = Product::query()
        .group(Product::category)
        .having(sum(Product::price).gt(Decimal::from(20)))
        .select((Product::category, sum(Product::price)))
        .all(db)
        .await
        .unwrap();
    let maxes = Product::query()
        .group(Product::category)
        .having(max(Product::qty).ge(10))
        .select((Product::category, max(Product::qty)))
        .all(db)
        .await
        .unwrap();
    let two = Product::query()
        .group((Product::category, Product::active))
        .having(count().ge(1))
        .having(sum(Product::qty).gt(5))
        .select((Product::category, Product::active, count()))
        .all(db)
        .await
        .unwrap();
    json!({
        "count": grouped(count_rows.into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "sum": grouped(sums.into_iter().map(|(c, n)| (vec![key(&c)], o(zero(n)))).collect()),
        "max": grouped(maxes.into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "two": grouped(two.into_iter().map(|(c, a, n)| (vec![key(&c), key(&a)], o(n))).collect()),
    })
}

async fn c09(db: &Db) -> Value {
    let n4 = |v: Option<Decimal>| v.map(|d| format!("{:.4}", d.round_dp(4)));
    let pq = Product::query()
        .order(Product::id)
        .select(Product::price * Product::qty)
        .all(db)
        .await
        .unwrap();
    let up = Product::query()
        .order(Product::id)
        .select(upper(Product::name))
        .all(db)
        .await
        .unwrap();
    let co = Product::query()
        .order(Product::id)
        .select(coalesce(Product::qty, 0) + 1)
        .all(db)
        .await
        .unwrap();
    let pair = Product::query()
        .order(Product::id)
        .limit(3)
        .select((Product::name, length(Product::name)))
        .all(db)
        .await
        .unwrap();
    let total = Product::query().select(count()).all(db).await.unwrap();
    let mut distinct = Product::query()
        .distinct()
        .select(Product::category)
        .all(db)
        .await
        .unwrap();
    distinct.sort();
    let sq = Product::query()
        .select(sum(Product::qty))
        .all(db)
        .await
        .unwrap();
    json!({
        "product": pq.into_iter().map(|v| n4(v)).collect::<Vec<_>>(),
        "upper": up, "coalesce": co, "pair": pair.into_iter().map(|(n, l)| json!([n, l])).collect::<Vec<_>>(),
        "count": total, "distinct": distinct, "sum_expr": sq,
    })
}

async fn c10(db: &Db) -> Value {
    let e = || Product::filter(Product::id.lt(Id::new(0)));
    json!({
        "count": e().count(db).await.unwrap(),
        "sum_qty": o(zero(e().sum(Product::qty, db).await.unwrap())),
        "sum_price": o(zero(e().sum(Product::price, db).await.unwrap())),
        "sum_weight": o(zero(e().sum(Product::weight, db).await.unwrap())),
        "sum_expr": o(zero(e().sum(Product::qty * 2, db).await.unwrap())),
        "avg": o(e().select(avg_decimal(Product::qty)).first(db).await.unwrap().flatten()),
        "min": o(e().minimum(Product::qty, db).await.unwrap()),
        "max": o(e().maximum(Product::shipped_on, db).await.unwrap()),
        "group": grouped(e().group(Product::category).select((Product::category, sum(Product::qty))).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(zero(n)))).collect()),
        "group_count": grouped(e().group(Product::category).select((Product::category, count())).all(db).await.unwrap().into_iter().map(|(c, n)| (vec![key(&c)], o(n))).collect()),
        "all_null_sum": o(zero(Product::filter(Product::name.eq("ink")).sum(Product::qty, db).await.unwrap())),
        "all_null_avg": o(Product::filter(Product::name.eq("ink")).select(avg_decimal(Product::qty)).first(db).await.unwrap().flatten()),
    })
}

async fn c11(db: &Db) -> Value {
    json!({
        "sum": o(zero(Product::query().distinct().sum(Product::qty, db).await.unwrap())),
        "avg": o(Product::query().select(avg_distinct_decimal(Product::qty)).first(db).await.unwrap().flatten()),
        "count": Product::query().select(count_distinct(Product::qty)).first(db).await.unwrap(),
        "sum_all": o(zero(Product::query().sum(Product::qty, db).await.unwrap())),
        "kitchen_sum": o(zero(Product::filter(Product::category.eq("kitchen")).distinct().sum(Product::weight, db).await.unwrap())),
    })
}

async fn c12(db: &Db) -> Value {
    Product::new()
        .set(Product::name, "huge")
        .set(Product::category, "office")
        .set(Product::big, Some(9_000_000_000_000))
        .set(Product::qty, Some(2_000_000_000))
        .set(Product::active, true)
        .create(db)
        .await
        .unwrap();
    json!({
        "sum_big": o(zero(Product::query().sum(Product::big, db).await.unwrap())),
        "sum_qty": o(zero(Product::query().sum(Product::qty, db).await.unwrap())),
        "max_big": o(Product::query().maximum(Product::big, db).await.unwrap()),
        "avg_big": o(Product::filter(Product::category.eq("office")).select(avg_decimal(Product::big)).first(db).await.unwrap().flatten()),
    })
}
