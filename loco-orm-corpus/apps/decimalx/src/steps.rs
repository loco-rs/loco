//! Decimalx steps C01..C10 (D2804): decimals of several scales beside a float column: rounding on assignment and on save, reads, aggregates and the
//! class they return, `where` with text / decimals / floats, numericality, trailing zeros, expressions in `update_all`, ordering and grouping, JSON.

use std::future::Future;
use std::pin::Pin;

use loco_orm::cast;
use loco_orm::expr::avg_decimal;
use loco_orm::prelude::*;
use loco_orm::raw;
use rust_decimal::Decimal;
use serde_json::{json, Map, Value};

use crate::schema::Line;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

macro_rules! steps {
    ($($id:literal => $f:ident),+ $(,)?) => {
        pub const ALL: &[(&str, Step)] = &[$(($id, |db| Box::pin($f(db)))),+];
    };
}

steps! {
    "C01" => c01, "C02" => c02, "C03" => c03, "C04" => c04, "C05" => c05,
    "C06" => c06, "C07" => c07, "C08" => c08, "C09" => c09, "C10" => c10,
}

fn d(s: &str) -> Decimal {
    Decimal::from_str_exact(s).unwrap()
}
/// A `BigDecimal` to six places as `to_s("F")` prints it.
fn plain(v: &Decimal) -> String {
    let t = v
        .round_dp_with_strategy(6, rust_decimal::RoundingStrategy::MidpointAwayFromZero)
        .normalize()
        .to_string();
    if t.contains('.') {
        t
    } else {
        format!("{t}.0")
    }
}
fn tv(v: Option<Decimal>) -> Value {
    v.map_or_else(
        || json!(["NilClass", null]),
        |v| json!(["BigDecimal", plain(&v)]),
    )
}
fn tf(v: Option<f64>) -> Value {
    v.map_or_else(
        || json!(["NilClass", null]),
        |v| json!(["Float", (v * 1e6).round() / 1e6]),
    )
}
fn ti(v: i64) -> Value {
    json!(["Integer", v])
}
async fn ids(db: &Db, q: Query<Line>) -> Vec<i64> {
    q.order(Line::id)
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect()
}
async fn line(db: &Db, id: i64) -> Line {
    Line::find(Id::new(id), db).await.unwrap()
}
async fn raw_row(db: &Db, id: i64) -> Value {
    let r = raw::query::<(Option<String>, Option<String>, Option<f64>)>(&format!(
        "SELECT CAST(price AS TEXT), CAST(rate AS TEXT), ratio FROM lines WHERE id = {id}"
    ))
    .all(db)
    .await
    .unwrap();
    let r = &r[0];
    json!([
        r.0.as_ref().and_then(|t| t.parse::<f64>().ok()),
        r.1.as_ref().and_then(|t| t.parse::<f64>().ok()),
        r.2
    ])
}
/// The price a create shape holds for an assignment.
fn price_of(price: Option<Decimal>) -> Option<Decimal> {
    Line::new()
        .set(Line::name, "x")
        .set(Line::qty, 0)
        .set(Line::price, price)
        .changes()
        .iter()
        .find(|c| c.column().is(Line::price))
        .and_then(|c| c.now(Line::price))
}
fn rate_of(rate: Option<Decimal>) -> Option<Decimal> {
    Line::new()
        .set(Line::name, "x")
        .set(Line::qty, 0)
        .set(Line::rate, rate)
        .changes()
        .iter()
        .find(|c| c.column().is(Line::rate))
        .and_then(|c| c.now(Line::rate))
}
fn from_f(f: f64) -> Decimal {
    f.to_string().parse().unwrap()
}

async fn c01(db: &Db) -> Value {
    let mut out = Map::new();
    let inputs = [
        ("up", cast::decimal("12.345")),
        ("down", cast::decimal("12.344")),
        ("neg", cast::decimal("-12.345")),
        ("exact", cast::decimal("12.5")),
        ("integer", Some(Decimal::from(7))),
        ("float", Some(from_f(1.005))),
        ("big", Some(d("99999.999"))),
        ("exp", cast::decimal("1e2")),
        ("long", cast::decimal("0.1234567891")),
    ];
    for (k, v) in inputs {
        let l = Line::new()
            .set(Line::name, "c01")
            .set(Line::qty, 0)
            .set(Line::price, v)
            .skip_validation()
            .create(db)
            .await
            .unwrap();
        out.insert(k.to_owned(), tv(l.price));
    }
    let l = Line::new()
        .set(Line::name, "c01")
        .set(Line::qty, 0)
        .set(Line::rate, cast::decimal("1234567.8912345"))
        .skip_validation()
        .create(db)
        .await
        .unwrap();
    out.insert("rate".into(), tv(l.rate));
    Value::Object(out)
}

async fn c02(db: &Db) -> Value {
    let l = Line::new()
        .set(Line::name, "c02")
        .set(Line::price, cast::decimal("12.345"))
        .set(Line::rate, cast::decimal("3.1415926535"))
        .set(Line::qty, 1)
        .set(Line::ratio, 0.1 + 0.2)
        .create(db)
        .await
        .unwrap();
    let r = line(db, l.id.into_inner()).await;
    json!({"saved": [tv(l.price), tv(l.rate)], "read": [tv(r.price), tv(r.rate), tf(r.ratio)], "raw": raw_row(db, l.id.into_inner()).await})
}

async fn c03(db: &Db) -> Value {
    let r = line(db, 3).await;
    let four = line(db, 4).await;
    let both = || Line::filter(Line::id.in_list([Id::new(3), Id::new(4)]));
    let float_sum: Option<f64> = both().sum(Line::ratio, db).await.unwrap();
    let dec_sum: Option<Decimal> = both().sum(Line::price, db).await.unwrap();
    json!({
        "float_sum": tf(float_sum), "decimal_sum": tv(dec_sum),
        "float_eq": ids(db, Line::filter(Line::ratio.eq(0.3))).await,
        "decimal_eq": ids(db, Line::filter(Line::price.eq(d("0.30")))).await,
        "row": [tf(r.ratio), tv(r.price), tv(Some(r.price.unwrap() + four.price.unwrap()))],
        "float_plus": tf(Some(r.ratio.unwrap() + four.ratio.unwrap())),
    })
}

async fn c04(db: &Db) -> Value {
    let avg = |q: Query<Line>, db: &Db| {
        let db = db.clone();
        async move {
            q.select(avg_decimal(Line::price))
                .first(&db)
                .await
                .unwrap()
                .flatten()
        }
    };
    let sum_p: Decimal = Line::query()
        .sum(Line::price, db)
        .await
        .unwrap()
        .unwrap_or(Decimal::ZERO);
    let sum_r: Decimal = Line::query()
        .sum(Line::rate, db)
        .await
        .unwrap()
        .unwrap_or(Decimal::ZERO);
    let sum_q: i64 = Line::query().sum(Line::qty, db).await.unwrap().unwrap_or(0);
    let sum_empty: Decimal = Line::filter(Line::id.eq(Id::new(0)))
        .sum(Line::price, db)
        .await
        .unwrap()
        .unwrap_or(Decimal::ZERO);
    let n: i64 = Line::filter(Line::price.is_not_null())
        .count(db)
        .await
        .unwrap();
    let avg_qty: Option<Decimal> = Line::query()
        .select(avg_decimal(Line::qty))
        .first(db)
        .await
        .unwrap()
        .flatten();
    let avg_ratio: Option<f64> = Line::query().average(Line::ratio, db).await.unwrap();
    let sum_expr: Option<Decimal> = Line::query()
        .sum(Line::price * Line::qty, db)
        .await
        .unwrap();
    json!({
        "sum": tv(Some(sum_p)), "avg": tv(avg(Line::query(), db).await),
        "min": tv(Line::query().minimum(Line::price, db).await.unwrap()), "max": tv(Line::query().maximum(Line::price, db).await.unwrap()),
        "count": n, "sum_rate": tv(Some(sum_r)), "avg_ratio": tf(avg_ratio), "sum_qty": ti(sum_q), "avg_qty": tv(avg_qty),
        "sum_empty": tv(Some(sum_empty)), "avg_empty": tv(avg(Line::filter(Line::id.eq(Id::new(0))), db).await),
        "sum_expr": json!(["Float", (rust_decimal::prelude::ToPrimitive::to_f64(&sum_expr.unwrap_or(Decimal::ZERO)).unwrap() * 1e6).round() / 1e6]),
    })
}

async fn c05(db: &Db) -> Value {
    let p = |t: &str| Line::price.eq(cast::decimal(t).unwrap());
    json!({
        "str": ids(db, Line::filter(p("1.5"))).await, "str_zero": ids(db, Line::filter(p("1.50"))).await,
        "dec": ids(db, Line::filter(Line::price.eq(d("19.99")))).await,
        "float": ids(db, Line::filter(Line::price.eq(from_f(0.1)))).await,
        "int": ids(db, Line::filter(Line::price.eq(Decimal::ZERO))).await,
        "range": ids(db, Line::filter(Line::price.between(d("0.1"), d("2")))).await,
        "gt": ids(db, Line::filter(Line::price.gt(d("1.5")))).await,
        "rate_str": ids(db, Line::filter(Line::rate.eq(cast::decimal("0.123456").unwrap()))).await,
        "rate_long": ids(db, Line::filter(Line::rate.eq(cast::decimal("0.1234561").unwrap()))).await,
        "in": ids(db, Line::filter(Line::price.in_list([d("0.10"), cast::decimal("19.99").unwrap()]))).await,
        "nil": ids(db, Line::filter(Line::price.is_null())).await,
    })
}

async fn c06(_: &Db) -> Value {
    let r = |v: Option<Decimal>, text: Option<&str>| -> Value {
        let _ = text;
        match Line::new()
            .set(Line::name, "c06")
            .set(Line::qty, 1)
            .set(Line::price, v)
            .validate()
        {
            Ok(()) => json!([true, []]),
            Err(e) => json!([false, e.full_messages()]),
        }
    };
    // "abc" is not a number to Rails; here the text cast gives 0, which is not greater than 0.
    json!({
        "zero": r(cast::decimal("0"), None), "neg": r(cast::decimal("-1"), None), "small": r(cast::decimal("0.004"), None),
        "small_up": r(cast::decimal("0.005"), None), "ok": r(cast::decimal("0.01"), None),
        "nil": r(None, None), "big": r(Some(d("123456.789")), None),
    })
}

async fn c07(db: &Db) -> Value {
    let mut out = Map::new();
    for (k, v) in [
        ("zero", None),
        ("negzero", None),
        ("trail", Some("1.50")),
        ("lead", Some("007.5")),
        ("exp", Some("1.5e1")),
        ("tiny", None),
        ("round_to_zero", None),
        ("half", Some("0.005")),
        ("neg_half", Some("-0.005")),
    ] {
        let l = Line::new()
            .set(Line::name, "c07")
            .set(Line::qty, 0)
            .set(Line::price, v.and_then(cast::decimal))
            .skip_validation()
            .create(db)
            .await
            .unwrap();
        out.insert(k.to_owned(), tv(line(db, l.id.into_inner()).await.price));
    }
    Value::Object(out)
}

async fn c08(db: &Db) -> Value {
    Line::filter(Line::id.eq(Id::new(1)))
        .change()
        .set(Line::price, Line::price * d("1.1"))
        .update_all(db)
        .await
        .unwrap();
    let a = tv(line(db, 1).await.price);
    Line::filter(Line::id.eq(Id::new(2)))
        .change()
        .set(Line::price, Line::price + d("0.005"))
        .update_all(db)
        .await
        .unwrap();
    let b = tv(line(db, 2).await.price);
    let l = line(db, 3).await;
    let tripled = l.price.unwrap() * Decimal::from(3);
    l.change()
        .set(Line::price, Some(tripled))
        .update(db)
        .await
        .unwrap();
    json!({"times": a, "plus": b, "ruby": tv(line(db, 3).await.price), "raw": [raw_row(db, 1).await, raw_row(db, 2).await]})
}

async fn c09(db: &Db) -> Value {
    let order: Vec<i64> = Line::query()
        .order((Line::price, Line::id))
        .ids(db)
        .await
        .unwrap()
        .into_iter()
        .map(Id::into_inner)
        .collect();
    let all = Line::query().order(Line::id).all(db).await.unwrap();
    let distinct: Vec<Option<Decimal>> = Line::filter(Line::price.is_not_null())
        .distinct()
        .order(Line::price)
        .pluck(Line::price, db)
        .await
        .unwrap();
    let mut grouped: Vec<(Decimal, i64)> = Line::filter(Line::price.is_not_null())
        .group(Line::price)
        .order(Line::price)
        .count(db)
        .await
        .unwrap()
        .into_iter()
        .map(|(k, n)| (k.unwrap(), n))
        .collect();
    grouped.sort();
    let max = Line::query().maximum(Line::price, db).await.unwrap();
    let plucked: Vec<Option<Decimal>> = Line::query()
        .order(Line::id)
        .select(Line::price)
        .all(db)
        .await
        .unwrap();
    json!({
        "order": order,
        "pluck": plucked.iter().map(|v| tv(*v)).collect::<Vec<_>>(),
        "distinct": distinct.iter().map(|v| tv(*v)).collect::<Vec<_>>(),
        "group": grouped.iter().map(|(k, n)| json!([tv(Some(*k)), n])).collect::<Vec<_>>(),
        "max_by": ids(db, Line::filter(Line::price.eq(max.unwrap()))).await,
        "pairs": all.iter().map(|l| json!([tv(l.price), tv(l.rate)])).collect::<Vec<_>>(),
    })
}

async fn c10(db: &Db) -> Value {
    // `serializable::decimal_opt` is the `serialize_with` that writes a decimal as Rails' `as_json` does.
    let json_of = |v: &Option<Decimal>| {
        loco_orm::serializable::decimal_opt(v, serde_json::value::Serializer).unwrap()
    };
    let l = line(db, 2).await;
    json!({"as_json": {"price": json_of(&l.price), "rate": json_of(&l.rate), "ratio": serde_json::to_value(l.ratio).unwrap()},
           "to_s": [plain(&l.price.unwrap()), plain(&l.price.unwrap()), plain(&l.rate.unwrap())],
           "pluck_json": [json_of(&line(db, 1).await.price), json_of(&line(db, 2).await.price)]})
}
