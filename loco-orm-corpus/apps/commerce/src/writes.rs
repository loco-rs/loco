//! Writing steps 17-45 (SPEC section 6). Writes go through `raw::execute` / `raw::query`
//! inside `db.transaction`: the `#[model]` structs are scalar-only subsets (D920).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use loco_orm::prelude::*;
use loco_orm::{raw, AsDbError, Primary, Retry, TxOptions};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::Barrier;

use crate::r#gen::{d2, dec, price_lines, Disc, NOW};
use crate::schema::Customer;

// ---------------------------------------------------------------- errors

#[derive(Debug)]
pub enum Fail {
    Db(loco_orm::Error),
    OutOfStock,
    Validation,
    Stale,
    NotFound,
}

impl From<loco_orm::Error> for Fail {
    fn from(e: loco_orm::Error) -> Self {
        Fail::Db(e)
    }
}

impl AsDbError for Fail {
    fn as_db_error(&self) -> Option<&loco_orm::Error> {
        match self {
            Fail::Db(e) => Some(e),
            _ => None,
        }
    }
}

impl Fail {
    /// The CONVENTIONS label (section 6): the database's `value_out_of_range` is
    /// `out_of_range`, and SQLite's lock timeout is `busy`.
    fn label(&self) -> &'static str {
        match self {
            Fail::Db(e) => match e.label() {
                "value_out_of_range" => "out_of_range",
                "lock_timeout" => "busy",
                l => l,
            },
            Fail::OutOfStock => "out_of_stock",
            Fail::Validation => "validation",
            Fail::Stale => "stale",
            Fail::NotFound => "not_found",
        }
    }

    fn json(&self) -> Value {
        json!({ "error": self.label() })
    }
}

type R<T> = Result<T, Fail>;

fn nows() -> String {
    NOW.to_string()
}

fn m(d: Decimal) -> Value {
    Value::String(d2(d))
}

fn retry() -> TxOptions {
    TxOptions::new().retry(Retry::times(3))
}

/// `bind` of an optional value: `None` binds a typed NULL.
trait BindOpt: Sized {
    fn bind_opt(self, v: Option<i64>) -> Self;
    fn bind_opt_str(self, v: Option<String>) -> Self;
}
impl BindOpt for raw::RawExecute {
    fn bind_opt(self, v: Option<i64>) -> Self {
        match v {
            Some(v) => self.bind(v),
            None => self.bind_null::<i64>(),
        }
    }
    fn bind_opt_str(self, v: Option<String>) -> Self {
        match v {
            Some(v) => self.bind(v),
            None => self.bind_null::<String>(),
        }
    }
}
impl BindOpt for raw::RawQuery<(i64,)> {
    fn bind_opt(self, v: Option<i64>) -> Self {
        match v {
            Some(v) => self.bind(v),
            None => self.bind_null::<i64>(),
        }
    }
    fn bind_opt_str(self, v: Option<String>) -> Self {
        match v {
            Some(v) => self.bind(v),
            None => self.bind_null::<String>(),
        }
    }
}

// ---------------------------------------------------------------- PLACE / ALLOC

#[derive(Clone)]
pub struct Place {
    pub customer: Option<i64>,
    pub email: Option<String>,
    pub key: String,
    pub lines: Vec<(String, i64)>,
    pub code: Option<String>,
    pub shipping: Decimal,
    pub tax_rate: Decimal,
    pub address: Option<i64>,
}

impl Place {
    fn guest(key: &str, email: &str, lines: &[(&str, i64)]) -> Self {
        Place {
            customer: None,
            email: Some(email.to_string()),
            key: key.to_string(),
            lines: lines.iter().map(|(s, q)| (s.to_string(), *q)).collect(),
            code: None,
            shipping: Decimal::ZERO,
            tax_rate: Decimal::ZERO,
            address: None,
        }
    }
}

/// ALLOC for one order (SPEC section 6): the lines are `(variant_id, quantity)` in sku order.
async fn alloc<E: Primary>(tx: &E, order_id: i64, lines: &[(i64, i64)]) -> R<()> {
    for (variant, qty) in lines {
        let mut remaining = *qty;
        let levels = raw::query::<(i64,)>(
            "SELECT il.id FROM inventory_levels il JOIN warehouses w ON w.id = il.warehouse_id \
             WHERE il.variant_id = ? AND w.active = 1 ORDER BY w.priority, il.warehouse_id",
        )
        .bind(*variant)
        .all(tx)
        .await?;
        for (level,) in levels {
            if remaining == 0 {
                break;
            }
            let mut taken = 0;
            for _attempt in 0..2 {
                let (on_hand, reserved) = raw::query::<(i64, i64)>(
                    "SELECT on_hand, reserved FROM inventory_levels WHERE id = ?",
                )
                .bind(level)
                .one(tx)
                .await?;
                let take = remaining.min(on_hand - reserved);
                if take <= 0 {
                    break;
                }
                let n = raw::execute(
                    "UPDATE inventory_levels SET reserved = reserved + ?, updated_at = ? \
                     WHERE id = ? AND on_hand - reserved >= ?",
                )
                .bind(take)
                .bind(nows())
                .bind(level)
                .bind(take)
                .run(tx)
                .await?;
                if n > 0 {
                    taken = take;
                    break;
                }
            }
            if taken > 0 {
                raw::execute(
                    "INSERT INTO stock_movements (inventory_level_id, delta, reason, order_id, note, created_at) \
                     VALUES (?, ?, 'reserve', ?, NULL, ?)",
                )
                .bind(level)
                .bind(taken)
                .bind(order_id)
                .bind(nows())
                .run(tx)
                .await?;
                remaining -= taken;
            }
        }
        if remaining > 0 {
            return Err(Fail::OutOfStock);
        }
    }
    Ok(())
}

/// PLACE inside an open transaction; returns the order id.
async fn place_tx<E: Primary>(tx: &E, p: &Place) -> R<i64> {
    // (1) idempotency
    if let Some((id,)) = raw::query::<(i64,)>("SELECT id FROM orders WHERE idempotency_key = ?")
        .bind(p.key.clone())
        .first(tx)
        .await?
    {
        return Ok(id);
    }
    // (2) discount
    let code = match &p.code {
        None => None,
        Some(c) => {
            let row = raw::query::<(i64, String, Option<Decimal>, Option<Decimal>, Option<Decimal>)>(
                "SELECT id, kind, percent_off, amount_off, minimum_subtotal FROM discount_codes \
                 WHERE lower(code) = lower(?) AND starts_at <= ? AND (ends_at IS NULL OR ends_at > ?)",
            )
            .bind(c.clone())
            .bind(nows())
            .bind(nows())
            .first(tx)
            .await?;
            Some(row.ok_or(Fail::Validation)?)
        }
    };
    let email = match (p.customer, &p.email) {
        (Some(c), _) => {
            raw::query::<(String,)>("SELECT email FROM customers WHERE id = ?")
                .bind(c)
                .one(tx)
                .await?
                .0
        }
        (None, Some(e)) => e.clone(),
        (None, None) => return Err(Fail::Validation),
    };
    // pricing inputs, merged by sku and sorted by sku (binary)
    let mut merged: BTreeMap<String, i64> = BTreeMap::new();
    for (sku, q) in &p.lines {
        *merged.entry(sku.clone()).or_insert(0) += q;
    }
    let mut lines = Vec::new(); // (variant_id, sku, title, qty, unit)
    for (sku, q) in &merged {
        let (id, over, price, title) = raw::query::<(i64, Option<Decimal>, Decimal, String)>(
            "SELECT v.id, v.price_override, p.price, p.title FROM variants v \
             JOIN products p ON p.id = v.product_id WHERE v.sku = ?",
        )
        .bind(sku.clone())
        .first(tx)
        .await?
        .ok_or(Fail::NotFound)?;
        lines.push((id, sku.clone(), title, *q, over.unwrap_or(price)));
    }
    let subtotal: Decimal = lines
        .iter()
        .map(|(_, _, _, q, u)| Decimal::from(*q) * *u)
        .sum();
    let disc = match &code {
        None => None,
        Some((_, kind, pct, amt, min)) => {
            if let Some(min) = min {
                if subtotal < *min {
                    return Err(Fail::Validation);
                }
            }
            Some(if kind == "percent" {
                Disc::Percent(pct.unwrap_or(Decimal::ZERO))
            } else {
                Disc::Fixed(amt.unwrap_or(Decimal::ZERO))
            })
        }
    };
    let priced = price_lines(
        &lines
            .iter()
            .map(|(_, _, _, q, u)| (*q, *u, p.tax_rate))
            .collect::<Vec<_>>(),
        disc,
    );
    // (3) the order
    let (order_id,) = raw::query::<(i64,)>(
        "INSERT INTO orders (number, customer_id, email, status, currency, subtotal, discount_total, \
         shipping_total, tax_total, total, refunded_total, idempotency_key, shipping_address_id, note, \
         placed_at, cancelled_at, lock_version, created_at, updated_at) \
         VALUES ('TMP-' || ?, ?, ?, 'pending', 'USD', 0, 0, 0, 0, 0, 0, ?, ?, NULL, ?, NULL, 0, ?, ?) RETURNING id",
    )
    .bind(p.key.clone())
    .bind_opt(p.customer)
    .bind(email)
    .bind(p.key.clone())
    .bind_opt(p.address)
    .bind(nows())
    .bind(nows())
    .bind(nows())
    .one(tx)
    .await?;
    // (4) lines
    for ((variant, sku, title, qty, unit), pr) in lines.iter().zip(&priced) {
        raw::execute(
            "INSERT INTO line_items (order_id, variant_id, sku, title, quantity, unit_price, discount_amount, \
             tax_rate, line_total, tax_amount, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
        )
        .bind(order_id)
        .bind(*variant)
        .bind(sku.clone())
        .bind(title.clone())
        .bind(*qty)
        .bind(*unit)
        .bind(pr.discount)
        .bind(p.tax_rate)
        .bind(pr.total)
        .bind(pr.tax)
        .bind(nows())
        .bind(nows())
        .run(tx)
        .await?;
    }
    // (5) ALLOC
    let alloc_lines: Vec<(i64, i64)> = lines.iter().map(|(v, _, _, q, _)| (*v, *q)).collect();
    alloc(tx, order_id, &alloc_lines).await?;
    let discount_total: Decimal = priced.iter().map(|x| x.discount).sum();
    let tax_total: Decimal = priced.iter().map(|x| x.tax).sum();
    // (6) discount use
    if let Some((code_id, ..)) = &code {
        let n = raw::execute(
            "UPDATE discount_codes SET times_used = times_used + 1 \
             WHERE id = ? AND (usage_limit IS NULL OR times_used < usage_limit)",
        )
        .bind(*code_id)
        .run(tx)
        .await?;
        if n == 0 {
            return Err(Fail::Validation);
        }
        raw::execute(
            "INSERT INTO order_discounts (order_id, discount_code_id, amount) VALUES (?,?,?)",
        )
        .bind(order_id)
        .bind(*code_id)
        .bind(discount_total)
        .run(tx)
        .await?;
    }
    // (7) totals and number
    let total = subtotal - discount_total + p.shipping + tax_total;
    raw::execute(
        "UPDATE orders SET number = '#' || (1000 + id), subtotal = ?, discount_total = ?, shipping_total = ?, \
         tax_total = ?, total = ?, updated_at = ? WHERE id = ?",
    )
    .bind(subtotal)
    .bind(discount_total)
    .bind(p.shipping)
    .bind(tax_total)
    .bind(total)
    .bind(nows())
    .bind(order_id)
    .run(tx)
    .await?;
    // (8) customer counter
    if let Some(c) = p.customer {
        raw::execute("UPDATE customers SET orders_count = orders_count + 1 WHERE id = ?")
            .bind(c)
            .run(tx)
            .await?;
    }
    Ok(order_id)
}

/// The commerce.18 result shape of order `id`.
async fn load_placed(db: &Db, id: i64) -> Value {
    let (number, status, subtotal, discount, shipping, tax, total) = raw::query::<(
        String,
        String,
        Decimal,
        Decimal,
        Decimal,
        Decimal,
        Decimal,
    )>(
        "SELECT number, status, subtotal, discount_total, shipping_total, tax_total, total FROM orders WHERE id = ?",
    )
    .bind(id)
    .one(db)
    .await
    .unwrap();
    let lines = raw::query::<(String, i64, Decimal, Decimal, Decimal, Decimal)>(
        "SELECT sku, quantity, unit_price, discount_amount, line_total, tax_amount FROM line_items \
         WHERE order_id = ? ORDER BY sku",
    )
    .bind(id)
    .all(db)
    .await
    .unwrap();
    let allocs = raw::query::<(String, String, i64)>(
        "SELECT v.sku, w.code, CAST(SUM(mv.delta) AS INTEGER) FROM stock_movements mv \
         JOIN inventory_levels il ON il.id = mv.inventory_level_id \
         JOIN variants v ON v.id = il.variant_id JOIN warehouses w ON w.id = il.warehouse_id \
         WHERE mv.order_id = ? AND mv.reason = 'reserve' GROUP BY v.sku, w.code, w.priority \
         ORDER BY v.sku, w.priority",
    )
    .bind(id)
    .all(db)
    .await
    .unwrap();
    json!({
        "number": number, "status": status, "subtotal": m(subtotal), "discount_total": m(discount),
        "shipping_total": m(shipping), "tax_total": m(tax), "total": m(total),
        "lines": lines.iter().map(|(sku, q, u, d, lt, tx)| json!({
            "sku": sku, "quantity": q, "unit_price": m(*u), "discount_amount": m(*d),
            "line_total": m(*lt), "tax_amount": m(*tx)})).collect::<Vec<_>>(),
        "allocations": allocs.iter().map(|(sku, w, q)| json!({
            "sku": sku, "warehouse": w, "quantity": q})).collect::<Vec<_>>(),
    })
}

/// PLACE in its own transaction, with the idempotency-race fallback.
async fn place(db: &Db, p: &Place) -> R<Value> {
    let r: R<i64> = db
        .transaction_with(retry(), async |tx| place_tx(tx, p).await)
        .await;
    match r {
        Ok(id) => Ok(load_placed(db, id).await),
        Err(Fail::Db(e)) if e.is_unique_violation() => {
            let (id,) = raw::query::<(i64,)>("SELECT id FROM orders WHERE idempotency_key = ?")
                .bind(p.key.clone())
                .one(db)
                .await?;
            Ok(load_placed(db, id).await)
        }
        Err(e) => Err(e),
    }
}

fn out(r: R<Value>) -> Value {
    r.unwrap_or_else(|e| e.json())
}

async fn int<E: Executor>(db: &E, sql: &str) -> i64 {
    raw::query::<(i64,)>(sql).one(db).await.unwrap().0
}

// ---------------------------------------------------------------- 17-20

pub async fn s17(db: &Db) -> Value {
    async fn create(db: &Db, raw_email: &str) -> Value {
        let email = raw_email.trim().to_lowercase();
        let r = raw::query::<(i64,)>(
            "INSERT INTO customers (email, first_name, last_name, phone, accepts_marketing, default_address_id, \
             orders_count, total_spent, created_at, updated_at) \
             VALUES (?, 'Jane', NULL, NULL, 0, NULL, 0, 0, ?, ?) RETURNING id",
        )
        .bind(email.clone())
        .bind(nows())
        .bind(nows())
        .one(db)
        .await;
        match r {
            Ok((id,)) => json!({"id": id, "email": email}),
            Err(e) => Fail::Db(e).json(),
        }
    }
    let first = create(db, "  Jane.Doe@Example.COM ").await;
    let second = create(db, "jane.doe@example.com").await;
    json!({"first": first, "second": second})
}

fn s18_place() -> Place {
    Place {
        customer: Some(2),
        email: None,
        key: "chk-0001".into(),
        lines: vec![
            ("MUG-1".into(), 1),
            ("TEE-M".into(), 2),
            ("TEE-S".into(), 12),
        ],
        code: Some("TENOFF".into()),
        shipping: dec("5.00"),
        tax_rate: dec("0.088750"),
        address: Some(2),
    }
}

pub async fn s18(db: &Db) -> Value {
    out(place(db, &s18_place()).await)
}

pub async fn s19(db: &Db) -> Value {
    let p = s18_place();
    let first = place(db, &p).await.unwrap();
    let second = place(db, &p).await.unwrap();
    let n = raw::query::<(i64,)>("SELECT COUNT(*) FROM orders WHERE idempotency_key = ?")
        .bind(p.key.clone())
        .one(db)
        .await
        .unwrap()
        .0;
    json!({"first_number": first["number"], "second_number": second["number"], "orders_with_key": n})
}

async fn reserved(db: &Db, level: i64) -> i64 {
    raw::query::<(i64,)>("SELECT reserved FROM inventory_levels WHERE id = ?")
        .bind(level)
        .one(db)
        .await
        .unwrap()
        .0
}

pub async fn s20(db: &Db) -> Value {
    let p = Place {
        customer: Some(1),
        email: None,
        key: "chk-oos".into(),
        lines: vec![("MUG-1".into(), 1), ("TEE-S".into(), 100)],
        code: None,
        shipping: Decimal::ZERO,
        tax_rate: Decimal::ZERO,
        address: None,
    };
    let result = out(place(db, &p).await);
    json!({"result": result, "reserved_after": {
        "L1": reserved(db, 1).await, "L2": reserved(db, 2).await, "L5": reserved(db, 5).await}})
}

// ---------------------------------------------------------------- 21-23 concurrency

/// Run `places` concurrently, released together by a barrier; one result per place.
async fn race(db: &Db, places: Vec<Place>) -> Vec<R<Value>> {
    let barrier = Arc::new(Barrier::new(places.len()));
    tokio::task::LocalSet::new()
        .run_until(async {
            let mut tasks = Vec::new();
            for p in places {
                let (db, barrier) = (db.clone(), barrier.clone());
                tasks.push(tokio::task::spawn_local(async move {
                    barrier.wait().await;
                    place(&db, &p).await
                }));
            }
            let mut results = Vec::new();
            for t in tasks {
                results.push(t.await.unwrap());
            }
            results
        })
        .await
}

pub async fn s21(db: &Db) -> Value {
    let places = (0..32)
        .map(|k| {
            Place::guest(
                &format!("race-{k}"),
                &format!("race-{k}@example.test"),
                &[("TEE-S", 1)],
            )
        })
        .collect();
    let results = race(db, places).await;
    let succeeded = results.iter().filter(|r| r.is_ok()).count();
    let oos = results
        .iter()
        .filter(|r| matches!(r, Err(Fail::OutOfStock)))
        .count();
    json!({"succeeded": succeeded, "out_of_stock": oos,
           "reserved_l1": reserved(db, 1).await, "reserved_l2": reserved(db, 2).await})
}

pub async fn s22(db: &Db) -> Value {
    let places = (0..8)
        .map(|_| Place::guest("dup-key", "dup@example.test", &[("SOCKS-1", 1)]))
        .collect();
    let results = race(db, places).await;
    let numbers: BTreeSet<String> = results
        .iter()
        .filter_map(|r| {
            r.as_ref()
                .ok()
                .map(|v| v["number"].as_str().unwrap().to_string())
        })
        .collect();
    let n = raw::query::<(i64,)>("SELECT COUNT(*) FROM orders WHERE idempotency_key = 'dup-key'")
        .one(db)
        .await
        .unwrap()
        .0;
    json!({"distinct_numbers_returned": numbers.len(), "orders_with_key": n})
}

pub async fn s23(db: &Db) -> Value {
    let places = ["once-a", "once-b"]
        .iter()
        .map(|k| {
            let mut p = Place::guest(k, &format!("{k}@example.test"), &[("SOCKS-1", 1)]);
            p.code = Some("ONCE".into());
            p
        })
        .collect();
    let results = race(db, places).await;
    let succeeded = results.iter().filter(|r| r.is_ok()).count();
    let mut errors: Vec<&str> = results
        .iter()
        .filter_map(|r| r.as_ref().err().map(Fail::label))
        .collect();
    errors.sort_unstable();
    json!({"succeeded": succeeded, "rejected": errors.len(), "rejected_errors": errors})
}

// ---------------------------------------------------------------- 24-30 order lifecycle

/// The succeeded payment of `kind` of the order (lowest id).
async fn payment_of<E: Executor>(db: &E, order: i64, kind: &str) -> R<Option<(i64, String)>> {
    Ok(raw::query::<(i64, String)>(
        "SELECT id, gateway FROM payments WHERE order_id = ? AND kind = ? AND status = 'succeeded' ORDER BY id LIMIT 1",
    )
    .bind(order)
    .bind(kind.to_string())
    .first(db)
    .await?)
}

async fn insert_payment<E: Primary>(
    tx: &E,
    order: i64,
    kind: &str,
    amount: Decimal,
    gateway: &str,
    gateway_ref: Option<String>,
    parent: Option<i64>,
) -> R<()> {
    raw::execute(
        "INSERT INTO payments (order_id, kind, status, amount, gateway, gateway_ref, error_code, \
         parent_payment_id, created_at, updated_at) VALUES (?, ?, 'succeeded', ?, ?, ?, NULL, ?, ?, ?)",
    )
    .bind(order)
    .bind(kind.to_string())
    .bind(amount)
    .bind(gateway.to_string())
    .bind_opt_str(gateway_ref)
    .bind_opt(parent)
    .bind(nows())
    .bind(nows())
    .run(tx)
    .await?;
    Ok(())
}

async fn capture(db: &Db, order: i64, loaded: i64, gateway_ref: &str) -> R<Value> {
    db.transaction_with(retry(), async |tx| -> R<()> {
        let (total, customer) = raw::query::<(Decimal, Option<i64>)>(
            "SELECT total, customer_id FROM orders WHERE id = ?",
        )
        .bind(order)
        .one(tx)
        .await?;
        let (auth, gateway) = payment_of(tx, order, "authorization")
            .await?
            .ok_or(Fail::NotFound)?;
        insert_payment(
            tx,
            order,
            "capture",
            total,
            &gateway,
            Some(gateway_ref.to_string()),
            Some(auth),
        )
        .await?;
        let n = raw::execute(
            "UPDATE orders SET status = 'paid', lock_version = lock_version + 1, updated_at = ? \
             WHERE id = ? AND lock_version = ?",
        )
        .bind(nows())
        .bind(order)
        .bind(loaded)
        .run(tx)
        .await?;
        if n == 0 {
            return Err(Fail::Stale);
        }
        if let Some(c) = customer {
            raw::execute("UPDATE customers SET total_spent = total_spent + ? WHERE id = ?")
                .bind(total)
                .bind(c)
                .run(tx)
                .await?;
        }
        Ok(())
    })
    .await?;
    let (status, lv, spent) = raw::query::<(String, i64, Option<String>)>(
        "SELECT o.status, o.lock_version, CAST(c.total_spent AS TEXT) FROM orders o \
         LEFT JOIN customers c ON c.id = o.customer_id WHERE o.id = ?",
    )
    .bind(order)
    .one(db)
    .await?;
    Ok(json!({"status": status, "lock_version": lv,
              "customer_total_spent": spent.map_or(Value::Null, |s| m(s.parse().unwrap()))}))
}

async fn lock_version(db: &Db, order: i64) -> i64 {
    raw::query::<(i64,)>("SELECT lock_version FROM orders WHERE id = ?")
        .bind(order)
        .one(db)
        .await
        .unwrap()
        .0
}

pub async fn s24(db: &Db) -> Value {
    let loaded = lock_version(db, 1).await;
    out(capture(db, 1, loaded, "ch_cap_1001").await)
}

pub async fn s25(db: &Db) -> Value {
    let loaded = lock_version(db, 1).await;
    let first = out(capture(db, 1, loaded, "ch_cap_1001").await);
    let second = out(capture(db, 1, loaded, "ch_cap_1001_b").await);
    json!({"first": first, "second": second})
}

/// Refund `amount` of the order inside `tx`; returns (status, refunded_total).
async fn refund_tx<E: Primary>(tx: &E, order: i64, amount: Decimal) -> R<(String, Decimal)> {
    let (total, refunded, customer) = raw::query::<(Decimal, Decimal, Option<i64>)>(
        "SELECT total, refunded_total, customer_id FROM orders WHERE id = ?",
    )
    .bind(order)
    .one(tx)
    .await?;
    let captured: Decimal = raw::query::<(Option<String>,)>(
        "SELECT CAST(SUM(amount) AS TEXT) FROM payments WHERE order_id = ? AND kind = 'capture' AND status = 'succeeded'",
    )
    .bind(order)
    .one(tx)
    .await?
    .0
    .map_or(Decimal::ZERO, |s| s.parse().unwrap());
    if refunded + amount > captured {
        return Err(Fail::Validation);
    }
    let (cap, gateway) = payment_of(tx, order, "capture")
        .await?
        .ok_or(Fail::NotFound)?;
    insert_payment(tx, order, "refund", amount, &gateway, None, Some(cap)).await?;
    let new_refunded = refunded + amount;
    let status = if new_refunded == total && total > Decimal::ZERO {
        "refunded"
    } else {
        "partially_refunded"
    };
    raw::execute(
        "UPDATE orders SET refunded_total = ?, status = ?, lock_version = lock_version + 1, updated_at = ? WHERE id = ?",
    )
    .bind(new_refunded)
    .bind(status.to_string())
    .bind(nows())
    .bind(order)
    .run(tx)
    .await?;
    if let Some(c) = customer {
        raw::execute("UPDATE customers SET total_spent = total_spent - ? WHERE id = ?")
            .bind(amount)
            .bind(c)
            .run(tx)
            .await?;
    }
    Ok((status.to_string(), new_refunded))
}

async fn refund(db: &Db, order: i64, amount: Decimal) -> R<(String, Decimal)> {
    db.transaction_with(retry(), async |tx| refund_tx(tx, order, amount).await)
        .await
}

async fn remaining_refund(db: &Db, order: i64) -> Decimal {
    let (c, r) = raw::query::<(Option<String>, String)>(
        "SELECT (SELECT CAST(SUM(amount) AS TEXT) FROM payments WHERE order_id = o.id AND kind = 'capture' \
         AND status = 'succeeded'), CAST(refunded_total AS TEXT) FROM orders o WHERE id = ?",
    )
    .bind(order)
    .one(db)
    .await
    .unwrap();
    c.map_or(Decimal::ZERO, |s| s.parse().unwrap()) - r.parse::<Decimal>().unwrap()
}

pub async fn s26(db: &Db) -> Value {
    let first = match refund(db, 2, dec("5.00")).await {
        Ok((s, r)) => json!({"status": s, "refunded_total": m(r)}),
        Err(e) => e.json(),
    };
    let rest = remaining_refund(db, 2).await + dec("0.01");
    let second = match refund(db, 2, rest).await {
        Ok((s, r)) => json!({"status": s, "refunded_total": m(r)}),
        Err(e) => e.json(),
    };
    json!({"first": first, "second": second})
}

pub async fn s27(db: &Db) -> Value {
    let rest = remaining_refund(db, 4).await;
    let r: R<(String, Decimal, Vec<Value>)> = db
        .transaction_with(retry(), async |tx| {
            let (status, refunded) = refund_tx(tx, 4, rest).await?;
            let lines = raw::query::<(i64, String, i64)>(
                "SELECT variant_id, sku, quantity FROM line_items WHERE order_id = 4 AND variant_id IS NOT NULL ORDER BY id",
            )
            .all(tx)
            .await?;
            let mut restocked = Vec::new();
            for (variant, sku, qty) in lines {
                let Some((level, wh)) = raw::query::<(i64, String)>(
                    "SELECT il.id, w.code FROM inventory_levels il JOIN warehouses w ON w.id = il.warehouse_id \
                     WHERE il.variant_id = ? AND w.active = 1 ORDER BY w.priority, il.warehouse_id LIMIT 1",
                )
                .bind(variant)
                .first(tx)
                .await?
                else {
                    continue;
                };
                raw::execute(
                    "INSERT INTO stock_movements (inventory_level_id, delta, reason, order_id, note, created_at) \
                     VALUES (?, ?, 'return', 4, NULL, ?)",
                )
                .bind(level)
                .bind(qty)
                .bind(nows())
                .run(tx)
                .await?;
                raw::execute("UPDATE inventory_levels SET on_hand = on_hand + ?, updated_at = ? WHERE id = ?")
                    .bind(qty)
                    .bind(nows())
                    .bind(level)
                    .run(tx)
                    .await?;
                restocked.push(json!({"sku": sku, "warehouse": wh, "quantity": qty}));
            }
            Ok((status, refunded, restocked))
        })
        .await;
    match r {
        Ok((s, rf, restocked)) => {
            json!({"status": s, "refunded_total": m(rf), "restocked": restocked})
        }
        Err(e) => e.json(),
    }
}

/// Outstanding reservation of the order per level, by level id: (level, sku, warehouse, quantity).
async fn outstanding<E: Executor>(tx: &E, order: i64) -> R<Vec<(i64, String, String, i64)>> {
    Ok(raw::query::<(i64, String, String, i64)>(
        "SELECT il.id, v.sku, w.code, CAST(SUM(CASE WHEN mv.reason IN ('reserve','release') THEN mv.delta ELSE 0 END) AS INTEGER) \
         FROM stock_movements mv JOIN inventory_levels il ON il.id = mv.inventory_level_id \
         JOIN variants v ON v.id = il.variant_id JOIN warehouses w ON w.id = il.warehouse_id \
         WHERE mv.order_id = ? GROUP BY il.id, v.sku, w.code \
         HAVING SUM(CASE WHEN mv.reason IN ('reserve','release') THEN mv.delta ELSE 0 END) > 0 ORDER BY il.id",
    )
    .bind(order)
    .all(tx)
    .await?)
}

async fn movement<E: Primary>(tx: &E, level: i64, delta: i64, reason: &str, order: i64) -> R<()> {
    raw::execute(
        "INSERT INTO stock_movements (inventory_level_id, delta, reason, order_id, note, created_at) \
         VALUES (?, ?, ?, ?, NULL, ?)",
    )
    .bind(level)
    .bind(delta)
    .bind(reason.to_string())
    .bind(order)
    .bind(nows())
    .run(tx)
    .await?;
    Ok(())
}

/// The cancellation of commerce.28 inside `tx`.
async fn cancel_tx<E: Primary>(tx: &E, order: i64) -> R<Vec<Value>> {
    let (status, total, customer) = raw::query::<(String, Decimal, Option<i64>)>(
        "SELECT status, total, customer_id FROM orders WHERE id = ?",
    )
    .bind(order)
    .one(tx)
    .await?;
    if status != "pending" {
        return Err(Fail::Validation);
    }
    raw::execute(
        "UPDATE orders SET status = 'cancelled', cancelled_at = ?, lock_version = lock_version + 1, updated_at = ? WHERE id = ?",
    )
    .bind(nows())
    .bind(nows())
    .bind(order)
    .run(tx)
    .await?;
    let mut released = Vec::new();
    for (level, sku, wh, q) in outstanding(tx, order).await? {
        movement(tx, level, -q, "release", order).await?;
        raw::execute(
            "UPDATE inventory_levels SET reserved = reserved - ?, updated_at = ? WHERE id = ?",
        )
        .bind(q)
        .bind(nows())
        .bind(level)
        .run(tx)
        .await?;
        released.push(json!({"sku": sku, "warehouse": wh, "quantity": q}));
    }
    if let Some((auth, gateway)) = payment_of(tx, order, "authorization").await? {
        insert_payment(tx, order, "void", total, &gateway, None, Some(auth)).await?;
    }
    if let Some(c) = customer {
        raw::execute("UPDATE customers SET orders_count = orders_count - 1 WHERE id = ?")
            .bind(c)
            .run(tx)
            .await?;
    }
    Ok(released)
}

pub async fn s28(db: &Db) -> Value {
    let r: R<Vec<Value>> = db
        .transaction_with(retry(), async |tx| cancel_tx(tx, 1).await)
        .await;
    match r {
        Ok(released) => {
            let status = raw::query::<(String,)>("SELECT status FROM orders WHERE id = 1")
                .one(db)
                .await
                .unwrap()
                .0;
            json!({"status": status, "released": released})
        }
        Err(e) => e.json(),
    }
}

pub async fn s29(db: &Db) -> Value {
    let r: R<Vec<Value>> = db
        .transaction_with(retry(), async |tx| cancel_tx(tx, 2).await)
        .await;
    match r {
        Ok(_) => json!({"status": "cancelled"}),
        Err(e) => e.json(),
    }
}

pub async fn s30(db: &Db) -> Value {
    let r: R<i64> = db
        .transaction_with(retry(), async |tx| {
            let mut movements = 0;
            for (level, _sku, _wh, q) in outstanding(tx, 2).await? {
                movement(tx, level, -q, "ship", 2).await?;
                movement(tx, level, -q, "release", 2).await?;
                movements += 2;
                raw::execute(
                    "UPDATE inventory_levels SET on_hand = on_hand - ?, reserved = reserved - ?, updated_at = ? WHERE id = ?",
                )
                .bind(q)
                .bind(q)
                .bind(nows())
                .bind(level)
                .run(tx)
                .await?;
            }
            raw::execute(
                "UPDATE orders SET status = 'fulfilled', lock_version = lock_version + 1, updated_at = ? WHERE id = 2",
            )
            .bind(nows())
            .run(tx)
            .await?;
            Ok(movements)
        })
        .await;
    match r {
        Ok(n) => json!({"status": "fulfilled", "movements": n}),
        Err(e) => e.json(),
    }
}

// ---------------------------------------------------------------- 32-45

pub async fn s32(db: &Db) -> Value {
    let r: R<(i64, i64)> = db
        .transaction_with(retry(), async |tx| {
            let (on_hand, reserved) = raw::query::<(i64, i64)>(
                "SELECT on_hand, reserved FROM inventory_levels WHERE id = 1",
            )
            .one(tx)
            .await?;
            if 7 < reserved {
                return Err(Fail::Validation);
            }
            let delta = 7 - on_hand;
            if delta != 0 {
                movement_null(tx, 1, delta, "adjust").await?;
                raw::execute(
                    "UPDATE inventory_levels SET on_hand = 7, updated_at = ? WHERE id = 1",
                )
                .bind(nows())
                .run(tx)
                .await?;
            }
            Ok((7, delta))
        })
        .await;
    match r {
        Ok((o, d)) => json!({"on_hand": o, "delta": d}),
        Err(e) => e.json(),
    }
}

async fn movement_null<E: Primary>(tx: &E, level: i64, delta: i64, reason: &str) -> R<()> {
    raw::execute(
        "INSERT INTO stock_movements (inventory_level_id, delta, reason, order_id, note, created_at) \
         VALUES (?, ?, ?, NULL, NULL, ?)",
    )
    .bind(level)
    .bind(delta)
    .bind(reason.to_string())
    .bind(nows())
    .run(tx)
    .await?;
    Ok(())
}

pub async fn s34(db: &Db) -> Value {
    let updated = raw::execute(
        "UPDATE products SET price = ROUND(price * 1.075, 2), lock_version = lock_version + 1, updated_at = ? \
         WHERE status = 'active' AND vendor = 'Acme Apparel'",
    )
    .bind(nows())
    .run(db)
    .await
    .unwrap();
    let sum = raw::query::<(Option<String>,)>(
        "SELECT CAST(SUM(price) AS TEXT) FROM products WHERE status = 'active' AND vendor = 'Acme Apparel'",
    )
    .one(db)
    .await
    .unwrap()
    .0
    .map_or(Decimal::ZERO, |s| s.parse().unwrap());
    json!({"updated": updated, "price_sum": m(sum)})
}

pub async fn s35(db: &Db) -> Value {
    let skus: Vec<String> = (0..50).map(|n| format!("SKU-UP-{n:02}")).collect();
    let marks = vec!["?"; skus.len()].join(",");
    let mut q =
        raw::query::<(String,)>(&format!("SELECT sku FROM variants WHERE sku IN ({marks})"));
    for s in &skus {
        q = q.bind(s.clone());
    }
    let existing = q.all(db).await.unwrap().len();
    let mut sql = String::from(
        "INSERT INTO variants (product_id, sku, title, price_override, position, weight_grams, barcode, \
         discontinued_at, created_at, updated_at) VALUES ",
    );
    sql.push_str(&vec!["(8, ?, ?, ?, ?, NULL, NULL, NULL, ?, ?)"; 50].join(", "));
    sql.push_str(
        " ON CONFLICT (sku) DO UPDATE SET title = excluded.title, price_override = excluded.price_override, \
         updated_at = excluded.updated_at",
    );
    let mut e = raw::execute(&sql);
    for (n, sku) in skus.iter().enumerate() {
        e = e
            .bind(sku.clone())
            .bind(format!("Imported {n}"))
            .bind(Decimal::from(n as i64) + dec("0.99"))
            .bind(100 + n as i64)
            .bind(nows())
            .bind(nows());
    }
    e.run(db).await.unwrap();
    json!({"inserted": 50 - existing, "updated": existing})
}

const COUNT_DEF: &str =
    "(SELECT COUNT(*) FROM orders o WHERE o.customer_id = c.id AND o.status <> 'cancelled')";
const SPENT_DEF: &str = "(SELECT ROUND(COALESCE(SUM(o.total - o.refunded_total), 0), 2) FROM orders o \
                         WHERE o.customer_id = c.id AND o.status IN ('paid','fulfilled','partially_refunded','refunded'))";

pub async fn s36(db: &Db) -> Value {
    let r: R<()> = db
        .transaction_with(retry(), async |tx| {
            raw::execute("UPDATE orders SET customer_id = 3 WHERE customer_id = 4").run(tx).await?;
            raw::execute("UPDATE addresses SET customer_id = 3 WHERE customer_id = 4").run(tx).await?;
            raw::execute(&format!(
                "UPDATE customers AS c SET orders_count = {COUNT_DEF}, total_spent = {SPENT_DEF}, updated_at = ? WHERE c.id = 3"
            ))
            .bind(nows())
            .run(tx)
            .await?;
            raw::execute("DELETE FROM customers WHERE id = 4").run(tx).await?;
            Ok(())
        })
        .await;
    if let Err(e) = r {
        return e.json();
    }
    let (count, spent) = raw::query::<(i64, String)>(
        "SELECT orders_count, CAST(total_spent AS TEXT) FROM customers WHERE id = 3",
    )
    .one(db)
    .await
    .unwrap();
    let addresses = int(db, "SELECT COUNT(*) FROM addresses WHERE customer_id = 3").await;
    json!({"orders_count": count, "total_spent": m(spent.parse().unwrap()), "addresses": addresses})
}

pub async fn s37(db: &Db) -> Value {
    let r: R<(i64, i64, i64)> = db
        .transaction_with(retry(), async |tx| {
            if int(
                tx,
                "SELECT COUNT(*) FROM inventory_levels WHERE variant_id = 10 AND on_hand > 0",
            )
            .await
                > 0
            {
                return Err(Fail::Validation);
            }
            let lines = int(tx, "SELECT COUNT(*) FROM line_items WHERE variant_id = 10").await;
            let levels = int(
                tx,
                "SELECT COUNT(*) FROM inventory_levels WHERE variant_id = 10",
            )
            .await;
            let movements = int(
                tx,
                "SELECT COUNT(*) FROM stock_movements WHERE inventory_level_id IN \
                 (SELECT id FROM inventory_levels WHERE variant_id = 10)",
            )
            .await;
            raw::execute("DELETE FROM variants WHERE id = 10")
                .run(tx)
                .await?;
            Ok((lines, levels, movements))
        })
        .await;
    match r {
        Ok((l, v, mv)) => {
            json!({"lines_detached": l, "levels_deleted": v, "movements_deleted": mv})
        }
        Err(e) => e.json(),
    }
}

async fn receive<E: Primary>(sp: &E, sku: &str, wh: &str, qty: i64) -> R<()> {
    let level = raw::query::<(i64,)>(
        "SELECT il.id FROM inventory_levels il JOIN variants v ON v.id = il.variant_id \
         JOIN warehouses w ON w.id = il.warehouse_id WHERE v.sku = ? AND w.code = ?",
    )
    .bind(sku.to_string())
    .bind(wh.to_string())
    .first(sp)
    .await?
    .ok_or(Fail::NotFound)?
    .0;
    movement_null(sp, level, qty, "receive").await?;
    raw::execute("UPDATE inventory_levels SET on_hand = on_hand + ?, updated_at = ? WHERE id = ?")
        .bind(qty)
        .bind(nows())
        .bind(level)
        .run(sp)
        .await?;
    Ok(())
}

pub async fn s38(db: &Db) -> Value {
    let rows = [
        ("TEE-M", "EWR", 10),
        ("NOPE", "EWR", 5),
        ("MUG-1", "LAX", 0),
        ("MUG-1", "LAX", 3),
        ("SOCKS-1", "ZZZ", 1),
    ];
    let r: R<(i64, Vec<Value>)> = db
        .transaction_with(retry(), async |tx| {
            let (mut applied, mut errors) = (0, Vec::new());
            for (i, (sku, wh, qty)) in rows.iter().enumerate() {
                let one: R<()> = tx
                    .transaction(async |sp| -> R<()> { receive(sp, sku, wh, *qty).await })
                    .await;
                match one {
                    Ok(()) => applied += 1,
                    Err(e) => errors.push(json!({"index": i, "error": e.label()})),
                }
            }
            Ok((applied, errors))
        })
        .await;
    match r {
        Ok((a, e)) => json!({"applied": a, "errors": e}),
        Err(e) => e.json(),
    }
}

async fn place_one(db: &Db, p: Place) -> Value {
    out(place(db, &p).await)
}

pub async fn s39(db: &Db) -> Value {
    let mut p = Place::guest("free-1", "", &[("STICKER-1", 3)]);
    p.customer = Some(5);
    p.email = None;
    place_one(db, p).await
}

pub async fn s40(db: &Db) -> Value {
    let a = place_one(
        db,
        Place::guest("yacht-1", "yacht-1@example.test", &[("YACHT-1", 1)]),
    )
    .await;
    let b = place_one(
        db,
        Place::guest("yacht-2", "yacht-2@example.test", &[("YACHT-1", 2)]),
    )
    .await;
    json!([a, b])
}

pub async fn s41(db: &Db) -> Value {
    let mut p = Place::guest("candy-1", "candy@example.test", &[("CANDY-1", 1)]);
    p.tax_rate = dec("0.500000");
    let v = place_one(db, p).await;
    json!({"tax_amount": v["lines"][0]["tax_amount"]})
}

pub async fn s42(db: &Db) -> Value {
    let rows = raw::query::<(i64, String, i64, i64, i64)>(
        "SELECT id, reason, delta, \
         CAST(SUM(CASE WHEN reason IN ('receive','ship','adjust','return') THEN delta ELSE 0 END) OVER (ORDER BY created_at, id) AS INTEGER), \
         CAST(SUM(CASE WHEN reason IN ('reserve','release') THEN delta ELSE 0 END) OVER (ORDER BY created_at, id) AS INTEGER) \
         FROM stock_movements WHERE inventory_level_id = 5 ORDER BY created_at, id",
    )
    .all(db)
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, reason, delta, on_hand, reserved)| {
                json!({"id": id, "reason": reason, "delta": delta,
                       "on_hand_after": on_hand, "reserved_after": reserved})
            })
            .collect(),
    )
}

pub async fn s43(db: &Db) -> Value {
    let cutoff = crate::steps::ago(7);
    let (mut batches, mut cancelled) = (0, 0);
    loop {
        let ids = raw::query::<(i64,)>(
            "SELECT id FROM orders WHERE status = 'pending' AND placed_at < ? AND NOT EXISTS \
             (SELECT 1 FROM payments p WHERE p.order_id = orders.id AND p.status = 'succeeded') ORDER BY id LIMIT 200",
        )
        .bind(cutoff.clone())
        .all(db)
        .await
        .unwrap();
        if ids.is_empty() {
            break;
        }
        batches += 1;
        let r: R<()> = db
            .transaction_with(retry(), async |tx| {
                for (id,) in &ids {
                    cancel_tx(tx, *id).await?;
                }
                Ok(())
            })
            .await;
        r.unwrap();
        cancelled += ids.len();
    }
    json!({"batches": batches, "cancelled": cancelled})
}

pub async fn s44(db: &Db) -> Value {
    let (mut rows, mut last) = (0u64, 0i64);
    let mut hasher = Sha256::new();
    loop {
        let page = Customer::filter(Customer::id.gt(Id::<Customer>::new(last)))
            .order_by(Customer::id.asc())
            .limit(1000)
            .all(db)
            .await
            .unwrap();
        let Some(tail) = page.last() else { break };
        last = *tail.id.get();
        for c in &page {
            hasher.update(format!(
                "{},{},{}\n",
                c.id.get(),
                c.email,
                d2(c.total_spent)
            ));
        }
        rows += page.len() as u64;
    }
    json!({"rows": rows, "sha256": format!("{:x}", hasher.finalize())})
}

pub async fn s45(db: &Db) -> Value {
    let mismatched = format!(
        "SELECT COUNT(*) FROM customers c WHERE c.orders_count <> {COUNT_DEF} \
         OR ABS(c.total_spent - {SPENT_DEF}) > 0.005"
    );
    let before = int(db, &mismatched).await;
    raw::execute(&format!(
        "UPDATE customers AS c SET orders_count = {COUNT_DEF}, total_spent = {SPENT_DEF}"
    ))
    .run(db)
    .await
    .unwrap();
    let updated = int(db, "SELECT COUNT(*) FROM customers").await;
    let after = int(db, &mismatched).await;
    json!({"mismatched_before": before, "updated": updated, "mismatched_after": after})
}
