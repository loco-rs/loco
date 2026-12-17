//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::expr::{avg_decimal, count, max, min, round, sum};
use loco_orm::prelude::*;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::schema::{Listing, Order, Seller};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

pub const ALL: &[(&str, Step)] = &[
    ("M01", |db| Box::pin(m01(db))),
    ("M02", |db| Box::pin(m02(db))),
    ("M03", |db| Box::pin(m03(db))),
    ("M04", |db| Box::pin(m04(db))),
    ("M05", |db| Box::pin(m05(db))),
    ("M06", |db| Box::pin(m06(db))),
    ("M07", |db| Box::pin(m07(db))),
    ("M08", |db| Box::pin(m08(db))),
    ("M09", |db| Box::pin(m09(db))),
    ("M10", |db| Box::pin(m10(db))),
    ("M11", |db| Box::pin(m11(db))),
    ("M12", |db| Box::pin(m12(db))),
    ("M13", |db| Box::pin(m13(db))),
    ("M14", |db| Box::pin(m14(db))),
    ("M15", |db| Box::pin(m15(db))),
    ("M16", |db| Box::pin(m16(db))),
    ("M17", |db| Box::pin(m17(db))),
    ("M18", |db| Box::pin(m18(db))),
    ("M19", |db| Box::pin(m19(db))),
    ("M20", |db| Box::pin(m20(db))),
    ("M21", |db| Box::pin(m21(db))),
    ("M22", |db| Box::pin(m22(db))),
];

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

/// Exact decimal string at `scale`, half away from zero (CONVENTIONS section 3).
fn dec(x: Decimal, scale: u32) -> String {
    let r = x.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero);
    let r = if r.is_zero() { Decimal::ZERO } else { r };
    format!("{:.*}", scale as usize, r)
}

fn odec(x: Option<Decimal>, scale: u32) -> Value {
    x.map_or(Value::Null, |v| json!(dec(v, scale)))
}

fn ids<T: AsRef<[i64]>>(v: T) -> Value {
    json!(v.as_ref())
}

async fn listing_ids(db: &Db, q: Query<Listing>) -> Value {
    let rows = q.order(Listing::id).all(db).await.unwrap();
    ids(rows.iter().map(|l| *l.id.get()).collect::<Vec<i64>>())
}

/// M01 per seller: count, sum, min, max (scale 2) and avg (scale 4) of price.
async fn m01(db: &Db) -> Value {
    type Row = (
        Id<Seller>,
        i64,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
    );
    let rows: Vec<Row> = Listing::query()
        .group(Listing::seller_id)
        .select((
            Listing::seller_id,
            count(),
            sum(Listing::price),
            min(Listing::price),
            max(Listing::price),
            avg_decimal(Listing::price),
        ))
        .order(Listing::seller_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([
            *r.0.get(),
            r.1,
            odec(r.2, 2),
            odec(r.3, 2),
            odec(r.4, 2),
            odec(r.5, 4)
        ]))
        .collect::<Vec<_>>())
}

/// M02 `price > 19.99`: the 19.99 row itself is not in.
async fn m02(db: &Db) -> Value {
    listing_ids(db, Listing::filter(Listing::price.gt(d("19.99")))).await
}

/// M03 equality on a decimal: `price = 10.10` and `price = 0.1` (stored `0.10`).
async fn m03(db: &Db) -> Value {
    json!({
        "ten_ten": listing_ids(db, Listing::filter(Listing::price.eq(d("10.10")))).await,
        "tenth": listing_ids(db, Listing::filter(Listing::price.eq(d("0.1")))).await,
        "cheap": listing_ids(db, Listing::filter(Listing::price.eq(d("0.99")))).await,
    })
}

/// M04 a closed range: `0.10 <= price <= 20.00`.
async fn m04(db: &Db) -> Value {
    listing_ids(
        db,
        Listing::filter(Listing::price.ge(d("0.10")) & Listing::price.le(d("20.00"))),
    )
    .await
}

/// M05 a three-digit decimal: `weight >= 1.5`, with the weights.
async fn m05(db: &Db) -> Value {
    let rows: Vec<(Id<Listing>, Decimal)> = Listing::filter(Listing::weight.ge(d("1.5")))
        .select((Listing::id, Listing::weight))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([*r.0.get(), dec(r.1, 3)]))
        .collect::<Vec<_>>())
}

/// M06 sales per listing: count, sum and avg of the total, sum of the unit prices.
async fn m06(db: &Db) -> Value {
    type Row = (
        Id<Listing>,
        i64,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
    );
    let rows: Vec<Row> = Order::query()
        .group(Order::listing_id)
        .select((
            Order::listing_id,
            count(),
            sum(Order::total),
            avg_decimal(Order::total),
            sum(Order::unit_price),
        ))
        .order(Order::listing_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([*r.0.get(), r.1, odec(r.2, 2), odec(r.3, 4), odec(r.4, 2)]))
        .collect::<Vec<_>>())
}

/// M07 gross sales per seller over a join.
async fn m07(db: &Db) -> Value {
    let rows: Vec<(Id<Seller>, Option<Decimal>)> = Order::query()
        .join_on::<Listing, _, _>(Listing::id.eq(Order::listing_id))
        .group(Listing::seller_id)
        .select((Listing::seller_id, sum(Order::total)))
        .order(Listing::seller_id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([*r.0.get(), odec(r.1, 2)]))
        .collect::<Vec<_>>())
}

async fn new_listing(db: &Db, title: &str, price: &str, weight: &str) -> Listing {
    Listing::new()
        .set(Listing::seller_id, Id::new(1))
        .set(Listing::title, title)
        .set(Listing::price, d(price))
        .set(Listing::weight, d(weight))
        .set(Listing::tax_rate, d("0.0000"))
        .set(Listing::stock, 1)
        .create(db)
        .await
        .unwrap()
}

/// M08 rounding on write: a value with more digits than the column's scale is stored at the
/// column's scale, half away from zero. Printed at scale 4 so a missing round shows.
async fn m08(db: &Db) -> Value {
    let cases = [
        ("r1", "10.005", "0.0005"),
        ("r2", "2.675", "0.0015"),
        ("r3", "0.004", "0.0004"),
        ("r4", "1.005", "2.5555"),
        ("r5", "7.125", "0.1235"),
    ];
    let mut out = Vec::new();
    for (title, price, weight) in cases {
        let made = new_listing(db, title, price, weight).await;
        let back = Listing::find(made.id, db).await.unwrap();
        out.push(json!([title, dec(back.price, 4), dec(back.weight, 4)]));
    }
    json!(out)
}

/// M09 rounding on update through a record.
async fn m09(db: &Db) -> Value {
    let l = Listing::find(Id::new(1), db).await.unwrap();
    l.change()
        .set(Listing::price, d("3.455"))
        .update(db)
        .await
        .unwrap();
    let back = Listing::find(Id::new(1), db).await.unwrap();
    json!(dec(back.price, 4))
}

/// M10 `update_all price = price * 1.1` for one seller: the product is computed by the
/// database and stored at the column's scale.
async fn m10(db: &Db) -> Value {
    let n = Listing::filter(Listing::seller_id.eq(Id::new(3)))
        .change()
        .set(Listing::price, Listing::price * d("1.1"))
        .update_all(db)
        .await
        .unwrap();
    let rows = Listing::filter(Listing::seller_id.eq(Id::new(3)))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    json!({"updated": n, "prices": rows.iter().map(|l| dec(l.price, 4)).collect::<Vec<_>>()})
}

/// M11 recompute every order total in the application (`qty * unit * (1 - discount)`, cents half
/// away) and write it back; the SQL sum equals the sum of the written totals.
async fn m11(db: &Db) -> Value {
    let orders = Order::query().order(Order::id).all(db).await.unwrap();
    let mut written = Decimal::ZERO;
    let mut out = Vec::new();
    for o in orders {
        let total = (Decimal::from(o.qty) * o.unit_price * (Decimal::ONE - o.discount))
            .round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
        written += total;
        let id = *o.id.get();
        o.change()
            .set(Order::total, total)
            .update(db)
            .await
            .unwrap();
        out.push(json!([id, dec(total, 2)]));
    }
    let sql_sum: Option<Decimal> = Order::query().sum(Order::total, db).await.unwrap();
    json!({"totals": out, "app_sum": dec(written, 2), "sql_sum": odec(sql_sum, 2)})
}

/// M12 an integer column averaged as a decimal (scale 4) and summed.
async fn m12(db: &Db) -> Value {
    let (s, a): (Option<i64>, Option<Decimal>) = Listing::query()
        .select((sum(Listing::stock), avg_decimal(Listing::stock)))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"sum": s, "avg": odec(a, 4)})
}

/// M13 aggregates over no rows: sum, avg, min and max are NULL (a sum prints `0.00`, as
/// ActiveRecord's `sum` does), count is 0.
async fn m13(db: &Db) -> Value {
    let (c, s, a, lo, hi): (
        i64,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
    ) = Listing::filter(Listing::id.eq(Id::new(0)))
        .select((
            count(),
            sum(Listing::price),
            avg_decimal(Listing::price),
            min(Listing::price),
            max(Listing::price),
        ))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"count": c, "sum": dec(s.unwrap_or(Decimal::ZERO), 2), "avg": odec(a, 4),
           "min": odec(lo, 2), "max": odec(hi, 2)})
}

/// M14 payout per seller: fee = gross x fee_rate rounded to cents half away from zero and half to
/// even, net = gross - fee.
async fn m14(db: &Db) -> Value {
    let sellers = Seller::query().order(Seller::id).all(db).await.unwrap();
    let mut out = Vec::new();
    for s in sellers {
        let gross: Option<Decimal> = Order::query()
            .join_on::<Listing, _, _>(Listing::id.eq(Order::listing_id))
            .filter(Listing::seller_id.eq(s.id))
            .sum(Order::total, db)
            .await
            .unwrap();
        let gross = gross.unwrap_or(Decimal::ZERO);
        let raw = gross * s.fee_rate;
        let away = raw.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero);
        let even = raw.round_dp_with_strategy(2, RoundingStrategy::MidpointNearestEven);
        out.push(json!([
            s.name,
            dec(gross, 2),
            dec(raw, 6),
            dec(away, 2),
            dec(even, 2),
            dec(gross - away, 2)
        ]));
    }
    json!(out)
}

/// M15 the three most expensive listings (price descending, id ascending).
async fn m15(db: &Db) -> Value {
    let rows: Vec<(Id<Listing>, Decimal)> = Listing::query()
        .select((Listing::id, Listing::price))
        .order((Listing::price.desc(), Listing::id.asc()))
        .limit(3)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([*r.0.get(), dec(r.1, 2)]))
        .collect::<Vec<_>>())
}

/// M16 a value that does not fit `decimal(12,2)`: PostgreSQL refuses it, SQLite stores it.
async fn m16(db: &Db) -> Value {
    let made = Listing::new()
        .set(Listing::seller_id, Id::new(1))
        .set(Listing::title, "huge")
        .set(Listing::price, d("99999999999.99"))
        .set(Listing::weight, d("1"))
        .set(Listing::tax_rate, d("0"))
        .set(Listing::stock, 1)
        .create(db)
        .await;
    match made {
        Ok(l) => json!({"stored": dec(Listing::find(l.id, db).await.unwrap().price, 2)}),
        // The corpus label is `out_of_range`; Loco names the variant `value_out_of_range`.
        Err(e) => json!({"error": e.label().replace("value_out_of_range", "out_of_range")}),
    }
}

/// M17 the CHECK `price >= 0`.
async fn m17(db: &Db) -> Value {
    let made = Listing::new()
        .set(Listing::seller_id, Id::new(1))
        .set(Listing::title, "negative")
        .set(Listing::price, d("-1.00"))
        .set(Listing::weight, d("1"))
        .set(Listing::tax_rate, d("0"))
        .set(Listing::stock, 1)
        .create(db)
        .await;
    json!({"error": made.err().map(|e| e.label().to_string())})
}

/// M18 tax: `round(price * tax_rate, 2)` in SQL for the seeded listings; avg and sum of the rates.
async fn m18(db: &Db) -> Value {
    let rows: Vec<(Id<Listing>, Decimal)> = Listing::filter(Listing::id.le(Id::new(9)))
        .select((Listing::id, round(Listing::price * Listing::tax_rate, 2)))
        .order(Listing::id)
        .all(db)
        .await
        .unwrap();
    let (a, s): (Option<Decimal>, Option<Decimal>) = Listing::filter(Listing::id.le(Id::new(9)))
        .select((avg_decimal(Listing::tax_rate), sum(Listing::tax_rate)))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!({"tax": rows.iter().map(|r| json!([*r.0.get(), dec(r.1, 2)])).collect::<Vec<_>>(),
           "avg_rate": odec(a, 6), "sum_rate": odec(s, 4)})
}

/// M19 numeric ordering: ascending price, ties by id (`0.01 < 0.10 < 0.99 < 10.10 < 1234.56`,
/// never the text order).
async fn m19(db: &Db) -> Value {
    let rows = Listing::query()
        .order((Listing::price.asc(), Listing::id.asc()))
        .limit(40)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|l| json!([*l.id.get(), dec(l.price, 2)]))
        .collect::<Vec<_>>())
}

/// M20 delete the orders under one currency unit and read what is left.
async fn m20(db: &Db) -> Value {
    let gone = Order::filter(Order::total.lt(d("1")))
        .delete_all(db)
        .await
        .unwrap();
    let left = Order::query().count(db).await.unwrap();
    let total: Option<Decimal> = Order::query().sum(Order::total, db).await.unwrap();
    json!({"deleted": gone, "left": left, "sum": odec(total, 2)})
}

/// M21 a product of two decimal columns compared with a third: `unit_price * discount < total`, with the product.
async fn m21(db: &Db) -> Value {
    let rows: Vec<(Id<Order>, Decimal)> =
        Order::filter((Order::unit_price * Order::discount).lt(Order::total))
            .select((Order::id, round(Order::unit_price * Order::discount, 4)))
            .order(Order::id)
            .all(db)
            .await
            .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([*r.0.get(), dec(r.1, 4)]))
        .collect::<Vec<_>>())
}

/// M22 an average that does not terminate (weights, scale 3, over 9+ rows): printed at scale 6.
async fn m22(db: &Db) -> Value {
    let (a,): (Option<Decimal>,) = Listing::filter(Listing::id.le(Id::new(9)))
        .select((avg_decimal(Listing::weight),))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    json!(odec(a, 6))
}
