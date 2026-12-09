//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::{
    cast, coalesce, coalesce_joined, count, date, exists, lower, not_exists, rank, sum, Window,
};
use serde_json::{json, Value};

use crate::r#gen::d2;
use crate::schema::{
    Customer, DiscountCode, InventoryLevel, LineItem, Order, Payment, Product, Stock, Variant,
    Warehouse,
};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("01", |db| Box::pin(s01(db))),
    ("02", |db| Box::pin(s02(db))),
    ("03", |db| Box::pin(s03(db))),
    ("04", |db| Box::pin(s04(db))),
    ("05", |db| Box::pin(s05(db))),
    ("06", |db| Box::pin(s06(db))),
    ("07", |db| Box::pin(s07(db))),
    ("08", |db| Box::pin(s08(db))),
    ("09", |db| Box::pin(s09(db))),
    ("10", |db| Box::pin(s10(db))),
    ("11", |db| Box::pin(s11(db))),
    ("12", |db| Box::pin(s12(db))),
    ("13", |db| Box::pin(s13(db))),
    ("14", |db| Box::pin(s14(db))),
    ("15", |db| Box::pin(s15(db))),
    ("16", |db| Box::pin(s16(db))),
    ("17", |db| Box::pin(crate::writes::s17(db))),
    ("18", |db| Box::pin(crate::writes::s18(db))),
    ("19", |db| Box::pin(crate::writes::s19(db))),
    ("20", |db| Box::pin(crate::writes::s20(db))),
    ("21", |db| Box::pin(crate::writes::s21(db))),
    ("22", |db| Box::pin(crate::writes::s22(db))),
    ("23", |db| Box::pin(crate::writes::s23(db))),
    ("24", |db| Box::pin(crate::writes::s24(db))),
    ("25", |db| Box::pin(crate::writes::s25(db))),
    ("26", |db| Box::pin(crate::writes::s26(db))),
    ("27", |db| Box::pin(crate::writes::s27(db))),
    ("28", |db| Box::pin(crate::writes::s28(db))),
    ("29", |db| Box::pin(crate::writes::s29(db))),
    ("30", |db| Box::pin(crate::writes::s30(db))),
    ("31", |db| Box::pin(crate::writes::s31(db))),
    ("32", |db| Box::pin(crate::writes::s32(db))),
    ("33", |db| Box::pin(crate::writes::s33(db))),
    ("34", |db| Box::pin(crate::writes::s34(db))),
    ("35", |db| Box::pin(crate::writes::s35(db))),
    ("36", |db| Box::pin(crate::writes::s36(db))),
    ("37", |db| Box::pin(crate::writes::s37(db))),
    ("38", |db| Box::pin(crate::writes::s38(db))),
    ("39", |db| Box::pin(crate::writes::s39(db))),
    ("40", |db| Box::pin(crate::writes::s40(db))),
    ("41", |db| Box::pin(crate::writes::s41(db))),
    ("42", |db| Box::pin(crate::writes::s42(db))),
    ("43", |db| Box::pin(crate::writes::s43(db))),
    ("44", |db| Box::pin(crate::writes::s44(db))),
    ("45", |db| Box::pin(crate::writes::s45(db))),
];

const CAPTURED: &str = "('paid','fulfilled','partially_refunded','refunded')";
const CAPTURED_L: [&str; 4] = ["paid", "fulfilled", "partially_refunded", "refunded"];

/// A decimal at the column scale (CONVENTIONS section 3).
fn m(d: Decimal) -> Value {
    Value::String(d2(d))
}

fn parse_dec(s: Option<String>) -> Decimal {
    s.map_or(Decimal::ZERO, |s| s.parse().unwrap())
}

fn tsv(t: Timestamp) -> Value {
    Value::String(t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string())
}

fn tso(t: Option<Timestamp>) -> Value {
    t.map_or(Value::Null, tsv)
}

fn now_ts() -> Timestamp {
    use chrono::TimeZone;
    chrono::Utc.from_utc_datetime(&crate::r#gen::now())
}

/// Storage text of NOW minus `days`, the way gen.rs writes timestamps.
pub fn ago(days: i64) -> String {
    crate::r#gen::ts(crate::r#gen::now() - chrono::Duration::days(days))
}

fn eff_price(v: &Variant, p: &Product) -> Decimal {
    v.price_override.unwrap_or(p.price)
}

/// 01 catalog_page: active products by published_at desc nulls last, id desc; variants preloaded.
async fn s01(db: &Db) -> Value {
    let total = Product::filter(Product::status.eq("active"))
        .count(db)
        .await
        .unwrap();
    let products = Product::filter(Product::status.eq("active"))
        .order_by((
            Product::published_at.desc().nulls_last(),
            Product::id.desc(),
        ))
        .limit(24)
        .all(db)
        .await
        .unwrap();
    let ids: Vec<Id<Product>> = products.iter().map(|p| p.id).collect();
    let variants = Variant::filter(Variant::product_id.in_list(ids))
        .order_by((Variant::position, Variant::id))
        .all(db)
        .await
        .unwrap();
    let items: Vec<Value> = products
        .iter()
        .map(|p| {
            let vs: Vec<Value> = variants
                .iter()
                .filter(|v| v.product_id == p.id)
                .map(|v| json!({"sku": v.sku, "price": m(eff_price(v, p))}))
                .collect();
            json!({"handle": p.handle, "title": p.title, "price": m(p.price), "variants": vs})
        })
        .collect();
    json!({"total": total, "items": items})
}

/// 02 product_stock: available per variant of `classic-tee`, grouped in SQL.
async fn s02(db: &Db) -> Value {
    let stock = InventoryLevel::query()
        .join(InventoryLevel::warehouse)
        .filter(Warehouse::active.eq(true))
        .group_by(InventoryLevel::variant_id)
        .select((
            InventoryLevel::variant_id.as_(Stock::variant),
            coalesce(sum(InventoryLevel::on_hand - InventoryLevel::reserved), 0)
                .as_(Stock::available),
        ));
    let rows: Vec<(String, i64)> = Variant::query()
        .join(Variant::product)
        .left_join_derived::<Stock, _, _, _>(stock, Stock::variant.eq(Variant::id))
        .filter(Product::handle.eq("classic-tee"))
        .order_by((Variant::position.asc(), Variant::id.asc()))
        .select((Variant::sku, coalesce_joined(Stock::available, 0)))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(sku, available)| json!({"sku": sku, "available": available}))
            .collect(),
    )
}

/// 03 legacy_compare_at: integer cents against a decimal price in SQL.
async fn s03(db: &Db) -> Value {
    let handles: Vec<String> = Product::query()
        .filter(Product::status.eq("active"))
        .filter(
            cast::<Decimal, _>(Product::compare_at_price_cents)
                .gt(Product::price * Decimal::from(100)),
        )
        .order_by(Product::id.asc())
        .select(Product::handle)
        .all(db)
        .await
        .unwrap();
    json!({"count": handles.len(), "handles": handles.iter().take(10).collect::<Vec<_>>()})
}

/// 04 customer_order_history: orders with lines and payments for customer 1.
async fn s04(db: &Db) -> Value {
    let orders = Order::filter(Order::customer_id.eq(Id::<Customer>::new(1)))
        .order_by((Order::placed_at.desc().nulls_last(), Order::id.desc()))
        .all(db)
        .await
        .unwrap();
    let ids: Vec<Id<Order>> = orders.iter().map(|o| o.id).collect();
    let lines = LineItem::filter(LineItem::order_id.in_list(ids.clone()))
        .order_by(LineItem::id)
        .all(db)
        .await
        .unwrap();
    let pays = Payment::filter(Payment::order_id.in_list(ids))
        .order_by(Payment::id)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        orders
            .iter()
            .map(|o| {
                let oid = o.id;
                let ls: Vec<Value> = lines
                    .iter()
                    .filter(|l| l.order_id == oid)
                    .map(|l| {
                        json!({"sku": l.sku, "quantity": l.quantity, "unit_price": m(l.unit_price),
                               "line_total": m(l.line_total), "tax_amount": m(l.tax_amount)})
                    })
                    .collect();
                let ps: Vec<Value> = pays
                    .iter()
                    .filter(|p| p.order_id == oid)
                    .map(|p| json!({"kind": p.kind, "status": p.status, "amount": m(p.amount)}))
                    .collect();
                json!({"number": o.number, "status": o.status, "placed_at": tso(o.placed_at),
                       "total": m(o.total), "refunded_total": m(o.refunded_total),
                       "lines": ls, "payments": ps})
            })
            .collect(),
    )
}

/// 05 order_lookup_exact: exact binary match on `number`.
async fn s05(db: &Db) -> Value {
    let mut out = Vec::new();
    for n in ["#1001", "#1001 ", "IMP-000042", "#9999999", "imp-000042"] {
        let o = Order::filter(Order::number.eq(n)).first(db).await.unwrap();
        out.push(match o {
            Some(o) => json!({"number": o.number, "status": o.status}),
            None => json!({"error": "not_found"}),
        });
    }
    Value::Array(out)
}

/// 06 revenue_by_day: grouped by UTC date in SQL, net in the application.
async fn s06(db: &Db) -> Value {
    let rows = Order::query()
        .filter(Order::status.in_list(CAPTURED_L))
        .filter(Order::placed_at.ge(now_ts() - chrono::Duration::days(14)))
        .filter(Order::placed_at.lt(now_ts()))
        .group_by(date(Order::placed_at))
        .select((
            date(Order::placed_at),
            count(),
            sum(Order::total),
            sum(Order::refunded_total),
        ))
        .order_by(date(Order::placed_at).asc())
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(day, n, gross, refunds)| {
                let g = gross.unwrap_or_default();
                let r = refunds.unwrap_or_default();
                json!({"day": day.unwrap().to_string(), "orders": n, "gross": m(g), "refunds": m(r), "net": m(g - r)})
            })
            .collect(),
    )
}

/// 07 top_products_by_units: join lines to products, top 10 by units.
async fn s07(db: &Db) -> Value {
    let rows = LineItem::query()
        .join_on::<Order, _, _>(Order::id.eq(LineItem::order_id))
        .join_on::<Variant, _, _>(Variant::id.eq(LineItem::variant_id))
        .join_on::<Product, _, _>(Product::id.eq(Variant::product_id))
        .filter(Order::status.in_list(CAPTURED_L))
        .filter(Order::placed_at.ge(now_ts() - chrono::Duration::days(30)))
        .filter(Order::placed_at.lt(now_ts()))
        .group_by((Product::id, Product::handle))
        .select((
            Product::id,
            Product::handle,
            sum(LineItem::quantity),
            sum(LineItem::line_total),
        ))
        .order_by((sum(LineItem::quantity).desc(), Product::id))
        .limit(10)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, handle, units, rev)| {
                json!({"product_id": id.get(), "handle": handle, "units": units.unwrap_or(0), "revenue": m(rev.unwrap_or(Decimal::ZERO))})
            })
            .collect(),
    )
}

/// 08 customer_ltv_rank: RANK() over total_spent.
async fn s08(db: &Db) -> Value {
    let rows = Customer::filter(Customer::orders_count.gt(0))
        .order_by((
            rank().over(Window::new().order_by(Customer::total_spent.desc())),
            Customer::id,
        ))
        .select((
            Customer::id,
            Customer::total_spent,
            rank().over(Window::new().order_by(Customer::total_spent.desc())),
        ))
        .limit(20)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, spent, rank)| json!({"customer_id": id.get(), "total_spent": m(spent), "rank": rank}))
            .collect(),
    )
}

/// 09 average_order_value: count and sum in SQL, the ratio in the application.
async fn s09(db: &Db) -> Value {
    let q = || {
        Order::filter(Order::status.in_list(CAPTURED_L))
            .filter(Order::placed_at.ge(now_ts() - chrono::Duration::days(30)))
            .filter(Order::placed_at.lt(now_ts()))
    };
    let n = q().count(db).await.unwrap();
    let sum = q()
        .sum(Order::total, db)
        .await
        .unwrap()
        .unwrap_or(Decimal::ZERO);
    let aov = if n == 0 {
        Value::Null
    } else {
        m(sum / Decimal::from(n))
    };
    json!({"orders": n, "sum": m(sum), "aov": aov})
}

/// 10 low_stock: available below 5 in active warehouses.
async fn s10(db: &Db) -> Value {
    let rows = InventoryLevel::query()
        .join_on::<Variant, _, _>(Variant::id.eq(InventoryLevel::variant_id))
        .join_on::<Warehouse, _, _>(Warehouse::id.eq(InventoryLevel::warehouse_id))
        .filter(Warehouse::active.eq(true))
        .filter((InventoryLevel::on_hand - InventoryLevel::reserved).lt(5))
        .order_by((
            InventoryLevel::on_hand - InventoryLevel::reserved,
            InventoryLevel::variant_id,
            InventoryLevel::warehouse_id,
        ))
        .select((
            Variant::sku,
            Warehouse::code,
            InventoryLevel::on_hand - InventoryLevel::reserved,
        ))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(sku, wh, a)| json!({"sku": sku, "warehouse": wh, "available": a}))
            .collect(),
    )
}

/// 11 discount_lookup: case-insensitive match, classified at NOW.
async fn s11(db: &Db) -> Value {
    let now = now_ts();
    let mut out = Vec::new();
    for input in [
        "blackfriday",
        "BLACKFRIDAY",
        "ONCE",
        "summer24",
        "future",
        "MAXED",
        "nope",
    ] {
        let row = DiscountCode::filter(lower(DiscountCode::code).eq(input.to_lowercase()))
            .select((
                DiscountCode::code,
                DiscountCode::times_used,
                DiscountCode::usage_limit,
                DiscountCode::starts_at,
                DiscountCode::ends_at,
            ))
            .first(db)
            .await
            .unwrap();
        out.push(match row {
            None => json!({"error": "not_found"}),
            Some((code, used, limit, starts, ends)) => {
                let reason = if starts > now {
                    Some("not_started")
                } else if ends.is_some_and(|e| e <= now) {
                    Some("expired")
                } else if limit.is_some_and(|l| used >= l) {
                    Some("exhausted")
                } else {
                    None
                };
                json!({"code": code, "valid": reason.is_none(), "reason": reason})
            }
        });
    }
    Value::Array(out)
}

/// 12 orders_needing_capture: EXISTS and NOT EXISTS subqueries.
async fn s12(db: &Db) -> Value {
    let auth = Payment::query().correlate::<Order>().filter(
        Payment::order_id.eq(Order::id)
            & Payment::kind.eq("authorization")
            & Payment::status.eq("succeeded"),
    );
    let captured = Payment::query()
        .correlate::<Order>()
        .filter(Payment::order_id.eq(Order::id) & Payment::kind.eq("capture"));
    let rows = Order::filter(Order::status.eq("pending"))
        .filter(Order::placed_at.lt(now_ts() - chrono::Duration::hours(1)))
        .filter(exists(auth) & not_exists(captured))
        .order_by(Order::id)
        .select(Order::number)
        .all(db)
        .await
        .unwrap();
    Value::Array(rows.into_iter().map(|r| json!(r)).collect())
}

/// 13 guest_vs_registered.
async fn s13(db: &Db) -> Value {
    let guest = Order::filter(Order::customer_id.is_null())
        .count(db)
        .await
        .unwrap();
    let registered = Order::filter(Order::customer_id.is_not_null())
        .count(db)
        .await
        .unwrap();
    json!({"guest": guest, "registered": registered})
}

/// 14 in_list_skus: empty, single and 40,000-element IN lists.
async fn s14(db: &Db) -> Value {
    let empty = Variant::filter(Variant::sku.in_list(Vec::<String>::new()))
        .count(db)
        .await
        .unwrap();
    let one = Variant::filter(Variant::sku.in_list(vec!["TEE-S".to_string()]))
        .count(db)
        .await
        .unwrap();
    let huge: Vec<String> = (0..40_000).map(|i| format!("BULK-{i:06}")).collect();
    let huge = Variant::filter(Variant::sku.in_list(huge))
        .count(db)
        .await
        .unwrap();
    json!({"empty": empty, "one": one, "huge": huge})
}

/// 15 payment_reconciliation: succeeded payments by order status and kind.
async fn s15(db: &Db) -> Value {
    let rows = Payment::filter(Payment::status.eq("succeeded"))
        .join_on::<Order, _, _>(Order::id.eq(Payment::order_id))
        .group_by((Order::status, Payment::kind))
        .select((Order::status, Payment::kind, sum(Payment::amount)))
        .all(db)
        .await
        .unwrap();
    let mut by: BTreeMap<(String, String), Decimal> = BTreeMap::new();
    for (s, k, a) in rows {
        by.insert((s, k), a.unwrap_or(Decimal::ZERO));
    }
    let get = |s: &str, k: &str| {
        m(by.get(&(s.to_string(), k.to_string()))
            .copied()
            .unwrap_or(Decimal::ZERO))
    };
    let mut out = serde_json::Map::new();
    for s in [
        "pending",
        "paid",
        "fulfilled",
        "cancelled",
        "refunded",
        "partially_refunded",
    ] {
        out.insert(
            s.to_string(),
            json!({"capture": get(s, "capture"), "refund": get(s, "refund")}),
        );
    }
    Value::Object(out)
}

/// 16 paid_orders_keyset_walk: keyset on (placed_at desc, id desc), pages of 100.
async fn s16(db: &Db) -> Value {
    let (mut pages, mut rows, mut id_sum) = (0i64, 0i64, 0i64);
    let mut first_ids = Vec::new();
    let mut after: Option<(Timestamp, Id<Order>)> = None;
    loop {
        let base =
            Order::filter(Order::status.in_list(vec!["paid".to_string(), "fulfilled".to_string()]))
                .filter(Order::placed_at.is_not_null());
        let q = match after {
            None => base,
            Some((t, id)) => {
                base.filter(Order::placed_at.lt(t) | (Order::placed_at.eq(t) & Order::id.lt(id)))
            }
        };
        let page = q
            .order_by((Order::placed_at.desc(), Order::id.desc()))
            .limit(100)
            .all(db)
            .await
            .unwrap();
        let Some(last) = page.last() else { break };
        pages += 1;
        rows += page.len() as i64;
        id_sum += page.iter().map(|o| *o.id.get()).sum::<i64>();
        if first_ids.len() < 5 {
            first_ids.push(*page[0].id.get());
        }
        after = Some((last.placed_at.unwrap(), last.id.clone()));
        if page.len() < 100 {
            break;
        }
    }
    json!({"pages": pages, "rows": rows, "id_sum": id_sum, "first_ids": first_ids})
}

#[allow(dead_code)]
fn unused(_: Option<Customer>, _: Option<DiscountCode>) {}
