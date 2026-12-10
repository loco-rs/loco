//! calcx3 steps E01..E06 (D2117). Each result is printed as `[Rails class, value]`, the class taken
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

steps! { "E01" => e01, "E02" => e02, "E03" => e03, "E04" => e04, "E05" => e05, "E06" => e06 }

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

/// E01 calculations through an association of a record: count, sum, maximum, ids, and an empty one.
async fn e01(db: &Db) -> Value {
    let three = Order::find(Id::new(3), db).await.unwrap();
    let four = Order::find(Id::new(4), db).await.unwrap();
    let items = || three.related(Order::line_items);
    json!({
        "count": items().count(db).await.unwrap(),
        "sum": o(zero(items().sum(LineItem::qty, db).await.unwrap())),
        "max": o(items().maximum(LineItem::qty, db).await.unwrap()),
        "avg": o(items().average(LineItem::qty, db).await.unwrap()),
        "ids": items().order_by(LineItem::id).ids(db).await.unwrap().iter().map(|i| *i.get()).collect::<Vec<_>>(),
        "empty_count": four.related(Order::line_items).count(db).await.unwrap(),
        "empty_sum": o(zero(four.related(Order::line_items).sum(LineItem::qty, db).await.unwrap())),
        "empty_max": o(four.related(Order::line_items).maximum(LineItem::qty, db).await.unwrap()),
    })
}

/// E02 a join duplicates rows: count, distinct count, count of a column, over a filter on the joined table.
async fn e02(db: &Db) -> Value {
    let joined = || {
        Order::query()
            .join(Order::line_items)
            .filter(LineItem::qty.le(5))
    };
    json!({
        "count": joined().count(db).await.unwrap(),
        "count_all": joined().select(count()).first(db).await.unwrap(),
        "distinct_orders": joined().select(count_distinct(Order::id)).first(db).await.unwrap(),
        "region": joined().select(count_of(Order::region)).first(db).await.unwrap(),
        "distinct_customer": joined().select(count_distinct(Order::customer)).first(db).await.unwrap(),
        "sum": o(zero(joined().sum(LineItem::qty, db).await.unwrap())),
        "max": o(joined().maximum(LineItem::qty, db).await.unwrap()),
        "min_customer": o(joined().minimum(Order::customer, db).await.unwrap()),
    })
}

/// E03 eager_load and a calculation: Rails counts distinct primary keys of the parent.
async fn e03(db: &Db) -> Value {
    let eager = || Order::query().eager_load(Order::line_items);
    json!({
        "count": eager().count(db).await.unwrap(),
        "count_where": eager().filter(LineItem::qty.eq(10)).count(db).await.unwrap(),
        "sum": o(zero(eager().sum(LineItem::qty, db).await.unwrap())),
        "limit": eager().limit(2).count(db).await.unwrap(),
        "ids": eager().order_by(Order::id).ids(db).await.unwrap().iter().map(|i| *i.get()).collect::<Vec<_>>(),
    })
}

/// E04 group, having, order by the aggregate, limit.
async fn e04(db: &Db) -> Value {
    let rows = Product::query()
        .group_by(Product::category)
        .having(count().gt(1))
        .order_by(sum(Product::qty).desc())
        .limit(2)
        .select((Product::category, sum(Product::qty)))
        .all(db)
        .await
        .unwrap();
    let by_count = Product::query()
        .group_by(Product::category)
        .order_by(count().desc())
        .order_by(Product::category.asc())
        .select((Product::category, count()))
        .all(db)
        .await
        .unwrap();
    let offset = Product::query()
        .group_by(Product::category)
        .order_by(Product::category.asc())
        .limit(1)
        .offset(1)
        .select((Product::category, count_of(Product::qty)))
        .all(db)
        .await
        .unwrap();
    json!({
        "having_order_limit": rows.into_iter().map(|(c, n)| json!([c, o(zero(n))])).collect::<Vec<_>>(),
        "by_count": by_count.into_iter().map(|(c, n)| json!([c, n])).collect::<Vec<_>>(),
        "offset": offset.into_iter().map(|(c, n)| json!([c, n])).collect::<Vec<_>>(),
    })
}

/// E05 grouped calculations and pluck over an empty set.
async fn e05(db: &Db) -> Value {
    let none = || Product::filter(Product::id.lt(Id::new(0)));
    let grouped_count = none()
        .group_by(Product::category)
        .select((Product::category, count()))
        .all(db)
        .await
        .unwrap();
    json!({
        "group_count": grouped_count.len(),
        "pluck": none().select(Product::name).all(db).await.unwrap().len(),
        "ids": none().ids(db).await.unwrap().len(),
        "avg": o(none().average(Product::qty, db).await.unwrap()),
        "min": o(none().minimum(Product::price, db).await.unwrap()),
        "max": o(none().maximum(Product::shipped_on, db).await.unwrap()),
        "sum_int": o(zero(none().sum(Product::qty, db).await.unwrap())),
        "sum_dec": o(zero(none().sum(Product::price, db).await.unwrap())),
        "sum_float": o(zero(none().sum(Product::weight, db).await.unwrap())),
        "count": none().count(db).await.unwrap(),
        "exists": none().exists(db).await.unwrap(),
    })
}

/// E06 `count(:all)` against `count(col)` over a left join that has NULLs.
async fn e06(db: &Db) -> Value {
    let left = || Order::query().left_join(Order::line_items);
    json!({
        "count": left().count(db).await.unwrap(),
        "all": left().select(count()).first(db).await.unwrap(),
        "item_id": left().select(count_of(LineItem::id)).first(db).await.unwrap(),
        "distinct_item": left().select(count_distinct(LineItem::product_id)).first(db).await.unwrap(),
        "distinct_order": left().select(count_distinct(Order::id)).first(db).await.unwrap(),
        "sum": o(zero(left().sum(LineItem::qty, db).await.unwrap())),
        "min": o(left().minimum(LineItem::qty, db).await.unwrap()),
    })
}
