//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::raw;
use serde_json::{json, Value};

use crate::r#gen::d2;
use crate::schema::{Customer, DiscountCode, LineItem, Order, Payment, Product, Variant};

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
    ("32", |db| Box::pin(crate::writes::s32(db))),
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
        .order_by((Product::published_at.desc().nulls_last(), Product::id.desc()))
        .limit(24)
        .all(db)
        .await
        .unwrap();
    let ids: Vec<i64> = products.iter().map(|p| *p.id.get()).collect();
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
                .filter(|v| v.product_id == *p.id.get())
                .map(|v| json!({"sku": v.sku, "price": m(eff_price(v, p))}))
                .collect();
            json!({"handle": p.handle, "title": p.title, "price": m(p.price), "variants": vs})
        })
        .collect();
    json!({"total": total, "items": items})
}

/// 02 product_stock: available per variant of `classic-tee`, grouped in SQL.
async fn s02(db: &Db) -> Value {
    let rows = raw::query::<(String, i64)>(
        "SELECT v.sku, COALESCE(SUM(l.on_hand - l.reserved), 0) \
         FROM variants v JOIN products p ON p.id = v.product_id \
         LEFT JOIN inventory_levels l ON l.variant_id = v.id \
           AND l.warehouse_id IN (SELECT id FROM warehouses WHERE active = 1) \
         WHERE p.handle = ? GROUP BY v.id, v.sku ORDER BY v.position, v.id",
    )
    .bind("classic-tee".to_string())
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
    let rows = raw::query::<(String,)>(
        "SELECT handle FROM products WHERE status = 'active' \
         AND compare_at_price_cents > price * 100 ORDER BY id",
    )
    .all(db)
    .await
    .unwrap();
    let handles: Vec<String> = rows.into_iter().map(|r| r.0).collect();
    json!({"count": handles.len(), "handles": handles.iter().take(10).collect::<Vec<_>>()})
}

/// 04 customer_order_history: orders with lines and payments for customer 1.
async fn s04(db: &Db) -> Value {
    let orders = Order::filter(Order::customer_id.eq(1))
        .order_by((Order::placed_at.desc().nulls_last(), Order::id.desc()))
        .all(db)
        .await
        .unwrap();
    let ids: Vec<i64> = orders.iter().map(|o| *o.id.get()).collect();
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
                let oid = *o.id.get();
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
    let rows = raw::query::<(String, i64, Option<String>, Option<String>)>(&format!(
        "SELECT date(placed_at), COUNT(*), CAST(SUM(total) AS TEXT), CAST(SUM(refunded_total) AS TEXT) \
         FROM orders WHERE status IN {CAPTURED} AND placed_at >= ? AND placed_at < ? \
         GROUP BY date(placed_at) ORDER BY date(placed_at)"
    ))
    .bind(ago(14))
    .bind(crate::r#gen::NOW.to_string())
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(day, n, gross, refunds)| {
                let (g, r) = (parse_dec(gross), parse_dec(refunds));
                json!({"day": day, "orders": n, "gross": m(g), "refunds": m(r), "net": m(g - r)})
            })
            .collect(),
    )
}

/// 07 top_products_by_units: join lines to products, top 10 by units.
async fn s07(db: &Db) -> Value {
    let rows = raw::query::<(i64, String, i64, Option<String>)>(&format!(
        "SELECT p.id, p.handle, SUM(li.quantity), CAST(SUM(li.line_total) AS TEXT) \
         FROM line_items li JOIN orders o ON o.id = li.order_id \
         JOIN variants v ON v.id = li.variant_id JOIN products p ON p.id = v.product_id \
         WHERE o.status IN {CAPTURED} AND o.placed_at >= ? AND o.placed_at < ? \
         GROUP BY p.id, p.handle ORDER BY SUM(li.quantity) DESC, p.id LIMIT 10"
    ))
    .bind(ago(30))
    .bind(crate::r#gen::NOW.to_string())
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, handle, units, rev)| {
                json!({"product_id": id, "handle": handle, "units": units, "revenue": m(parse_dec(rev))})
            })
            .collect(),
    )
}

/// 08 customer_ltv_rank: RANK() over total_spent.
async fn s08(db: &Db) -> Value {
    let rows = raw::query::<(i64, Decimal, i64)>(
        "SELECT id, total_spent, RANK() OVER (ORDER BY total_spent DESC) AS rnk \
         FROM customers WHERE orders_count > 0 ORDER BY rnk, id LIMIT 20",
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, spent, rank)| json!({"customer_id": id, "total_spent": m(spent), "rank": rank}))
            .collect(),
    )
}

/// 09 average_order_value: count and sum in SQL, the ratio in the application.
async fn s09(db: &Db) -> Value {
    let (n, sum) = raw::query::<(i64, Option<String>)>(&format!(
        "SELECT COUNT(*), CAST(SUM(total) AS TEXT) FROM orders \
         WHERE status IN {CAPTURED} AND placed_at >= ? AND placed_at < ?"
    ))
    .bind(ago(30))
    .bind(crate::r#gen::NOW.to_string())
    .one(db)
    .await
    .unwrap();
    let sum = parse_dec(sum);
    let aov = if n == 0 { Value::Null } else { m(sum / Decimal::from(n)) };
    json!({"orders": n, "sum": m(sum), "aov": aov})
}

/// 10 low_stock: available below 5 in active warehouses.
async fn s10(db: &Db) -> Value {
    let rows = raw::query::<(String, String, i64)>(
        "SELECT v.sku, w.code, l.on_hand - l.reserved AS available \
         FROM inventory_levels l JOIN variants v ON v.id = l.variant_id \
         JOIN warehouses w ON w.id = l.warehouse_id \
         WHERE w.active = 1 AND l.on_hand - l.reserved < ? \
         ORDER BY available, l.variant_id, l.warehouse_id",
    )
    .bind(5i64)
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
    for input in ["blackfriday", "BLACKFRIDAY", "ONCE", "summer24", "future", "MAXED", "nope"] {
        let row = raw::query::<(String, i32, Option<i32>, Timestamp, Option<Timestamp>)>(
            "SELECT code, times_used, usage_limit, starts_at, ends_at FROM discount_codes \
             WHERE lower(code) = lower(?)",
        )
        .bind(input.to_string())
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
    let rows = raw::query::<(String,)>(
        "SELECT o.number FROM orders o WHERE o.status = 'pending' AND o.placed_at < ? \
         AND EXISTS (SELECT 1 FROM payments p WHERE p.order_id = o.id AND p.kind = 'authorization' AND p.status = 'succeeded') \
         AND NOT EXISTS (SELECT 1 FROM payments p WHERE p.order_id = o.id AND p.kind = 'capture') \
         ORDER BY o.id",
    )
    .bind(crate::r#gen::ts(crate::r#gen::now() - chrono::Duration::hours(1)))
    .all(db)
    .await
    .unwrap();
    Value::Array(rows.into_iter().map(|r| json!(r.0)).collect())
}

/// 13 guest_vs_registered.
async fn s13(db: &Db) -> Value {
    let guest = Order::filter(Order::customer_id.is_null()).count(db).await.unwrap();
    let registered = Order::filter(Order::customer_id.is_not_null()).count(db).await.unwrap();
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
    let huge = Variant::filter(Variant::sku.in_list(huge)).count(db).await.unwrap();
    json!({"empty": empty, "one": one, "huge": huge})
}

/// 15 payment_reconciliation: succeeded payments by order status and kind.
async fn s15(db: &Db) -> Value {
    let rows = raw::query::<(String, String, Option<String>)>(
        "SELECT o.status, p.kind, CAST(SUM(p.amount) AS TEXT) FROM payments p \
         JOIN orders o ON o.id = p.order_id WHERE p.status = 'succeeded' \
         GROUP BY o.status, p.kind",
    )
    .all(db)
    .await
    .unwrap();
    let mut by: BTreeMap<(String, String), Decimal> = BTreeMap::new();
    for (s, k, a) in rows {
        by.insert((s, k), parse_dec(a));
    }
    let get = |s: &str, k: &str| m(by.get(&(s.to_string(), k.to_string())).copied().unwrap_or(Decimal::ZERO));
    let mut out = serde_json::Map::new();
    for s in ["pending", "paid", "fulfilled", "cancelled", "refunded", "partially_refunded"] {
        out.insert(s.to_string(), json!({"capture": get(s, "capture"), "refund": get(s, "refund")}));
    }
    Value::Object(out)
}

/// 16 paid_orders_keyset_walk: keyset on (placed_at desc, id desc), pages of 100.
async fn s16(db: &Db) -> Value {
    let (mut pages, mut rows, mut id_sum) = (0i64, 0i64, 0i64);
    let mut first_ids = Vec::new();
    let mut after: Option<(Timestamp, Id<Order>)> = None;
    loop {
        let base = Order::filter(Order::status.in_list(vec!["paid".to_string(), "fulfilled".to_string()]))
            .filter(Order::placed_at.is_not_null());
        let q = match after {
            None => base,
            Some((t, id)) => base.filter(
                Order::placed_at.lt(t) | (Order::placed_at.eq(t) & Order::id.lt(id)),
            ),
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
