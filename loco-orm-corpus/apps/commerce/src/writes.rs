//! Writing steps 17-45 (SPEC section 6), all through the typed loco-orm API inside
//! `db.transaction_with`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use loco_orm::prelude::*;
use loco_orm::{AsDbError, Primary, Retry, TxOptions};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::Barrier;

use crate::r#gen::{d2, dec, price_lines, Disc};
use crate::schema::*;
use loco_orm::sql::{case, count, lower, not_exists, round, sum, Window};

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
                // SQLite BUSY is a `StatementTimeout` (Rails, D1838); PostgreSQL has no such step here.
                "lock_timeout" | "statement_timeout" => "busy",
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

fn m(d: Decimal) -> Value {
    Value::String(d2(d))
}

fn retry() -> TxOptions {
    TxOptions::new().retry(Retry::times(3))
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
        let levels = InventoryLevel::query()
            .joins(InventoryLevel::warehouse)
            .filter(InventoryLevel::variant_id.eq(Id::<Variant>::new(*variant)))
            .filter(Warehouse::active.eq(true))
            .order((
                Warehouse::priority.asc(),
                InventoryLevel::warehouse_id.asc(),
            ))
            .select(InventoryLevel::id)
            .all()
            .on(tx)
            .await?;
        for level in levels {
            if remaining == 0 {
                break;
            }
            let mut taken = 0;
            for _attempt in 0..2 {
                let (on_hand, reserved) = InventoryLevel::filter(InventoryLevel::id.eq(level))
                    .select((InventoryLevel::on_hand, InventoryLevel::reserved))
                    .one()
                    .on(tx)
                    .await?;
                let take = remaining.min(i64::from(on_hand - reserved));
                if take <= 0 {
                    break;
                }
                let take32 = take as i32;
                let n = InventoryLevel::filter(
                    InventoryLevel::id.eq(level)
                        & (InventoryLevel::on_hand - InventoryLevel::reserved).ge(take32),
                )
                .change()
                .set(InventoryLevel::reserved, InventoryLevel::reserved + take32)
                .set(InventoryLevel::updated_at, now_ts())
                .update_all()
                .on(tx)
                .await?;
                if n > 0 {
                    taken = take;
                    break;
                }
            }
            if taken > 0 {
                StockMovement::new()
                    .set(StockMovement::inventory_level_id, level)
                    .set(StockMovement::delta, taken as i32)
                    .set(StockMovement::reason, "reserve".to_string())
                    .set(StockMovement::order_id, Some(Id::new(order_id)))
                    .set(StockMovement::note, None)
                    .create()
                    .on(tx)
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

fn now_ts() -> Timestamp {
    use chrono::TimeZone;
    chrono::Utc.from_utc_datetime(&crate::r#gen::now())
}

/// PLACE inside an open transaction; returns the order id.
async fn place_tx<E: Primary>(tx: &E, p: &Place) -> R<i64> {
    // (1) idempotency
    if let Some(id) = Order::filter(Order::idempotency_key.eq(p.key.clone()))
        .select(Order::id)
        .first()
        .on(tx)
        .await?
    {
        return Ok(*id.get());
    }
    // (2) discount
    let code = match &p.code {
        None => None,
        Some(c) => {
            let row = DiscountCode::filter(
                lower(DiscountCode::code).eq(c.to_lowercase())
                    & DiscountCode::starts_at.le(now_ts())
                    & (DiscountCode::ends_at.is_null() | DiscountCode::ends_at.gt(now_ts())),
            )
            .first()
            .on(tx)
            .await?;
            Some(row.ok_or(Fail::Validation)?)
        }
    };
    let email = match (p.customer, &p.email) {
        (Some(c), _) => Customer::find(Id::new(c)).on(tx).await?.email,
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
        let (id, over, price, title) = Variant::query()
            .joins(Variant::product)
            .filter(Variant::sku.eq(sku.clone()))
            .select((
                Variant::id,
                Variant::price_override,
                Product::price,
                Product::title,
            ))
            .first()
            .on(tx)
            .await?
            .ok_or(Fail::NotFound)?;
        lines.push((*id.get(), sku.clone(), title, *q, over.unwrap_or(price)));
    }
    let subtotal: Decimal = lines
        .iter()
        .map(|(_, _, _, q, u)| Decimal::from(*q) * *u)
        .sum();
    let disc = match &code {
        None => None,
        Some(c) => {
            if let Some(min) = c.minimum_subtotal
                && subtotal < min
            {
                return Err(Fail::Validation);
            }
            Some(if c.kind == "percent" {
                Disc::Percent(c.percent_off.unwrap_or(Decimal::ZERO))
            } else {
                Disc::Fixed(c.amount_off.unwrap_or(Decimal::ZERO))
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
    let order = Order::new()
        .set(Order::number, format!("TMP-{}", p.key))
        .set(Order::customer_id, p.customer.map(Id::new))
        .set(Order::email, email)
        .set(Order::status, "pending".to_string())
        .set(Order::currency, "USD".to_string())
        .set(Order::subtotal, Decimal::ZERO)
        .set(Order::discount_total, Decimal::ZERO)
        .set(Order::shipping_total, Decimal::ZERO)
        .set(Order::tax_total, Decimal::ZERO)
        .set(Order::total, Decimal::ZERO)
        .set(Order::refunded_total, Decimal::ZERO)
        .set(Order::idempotency_key, Some(p.key.clone()))
        .set(Order::shipping_address_id, p.address)
        .set(Order::note, None)
        .set(Order::placed_at, Some(now_ts()))
        .set(Order::cancelled_at, None)
        .create()
        .on(tx)
        .await?;
    let order_id = *order.id.get();
    // (4) lines
    for ((variant, sku, title, qty, unit), pr) in lines.iter().zip(&priced) {
        LineItem::new()
            .set(LineItem::order_id, order.id)
            .set(LineItem::variant_id, Some(Id::new(*variant)))
            .set(LineItem::sku, sku.clone())
            .set(LineItem::title, title.clone())
            .set(LineItem::quantity, *qty as i32)
            .set(LineItem::unit_price, *unit)
            .set(LineItem::discount_amount, pr.discount)
            .set(LineItem::tax_rate, p.tax_rate)
            .set(LineItem::line_total, pr.total)
            .set(LineItem::tax_amount, pr.tax)
            .create()
            .on(tx)
            .await?;
    }
    // (5) ALLOC
    let alloc_lines: Vec<(i64, i64)> = lines.iter().map(|(v, _, _, q, _)| (*v, *q)).collect();
    alloc(tx, order_id, &alloc_lines).await?;
    let discount_total: Decimal = priced.iter().map(|x| x.discount).sum();
    let tax_total: Decimal = priced.iter().map(|x| x.tax).sum();
    // (6) discount use
    if let Some(c) = &code {
        let n = DiscountCode::filter(
            DiscountCode::id.eq(c.id)
                & (DiscountCode::usage_limit.is_null()
                    | DiscountCode::times_used.lt(DiscountCode::usage_limit)),
        )
        .change()
        .set(DiscountCode::times_used, DiscountCode::times_used + 1)
        .set(DiscountCode::updated_at, now_ts())
        .update_all()
        .on(tx)
        .await?;
        if n == 0 {
            return Err(Fail::Validation);
        }
        OrderDiscount::new()
            .set(OrderDiscount::order_id, order.id)
            .set(OrderDiscount::discount_code_id, c.id)
            .set(OrderDiscount::amount, discount_total)
            .create()
            .on(tx)
            .await?;
    }
    // (7) totals and number
    let total = subtotal - discount_total + p.shipping + tax_total;
    Order::filter(Order::id.eq(order.id))
        .change()
        .set(Order::number, format!("#{}", 1000 + order_id))
        .set(Order::subtotal, subtotal)
        .set(Order::discount_total, discount_total)
        .set(Order::shipping_total, p.shipping)
        .set(Order::tax_total, tax_total)
        .set(Order::total, total)
        .keep_version()
        .set(Order::updated_at, now_ts())
        .update_all()
        .on(tx)
        .await?;
    // (8) customer counter
    if let Some(c) = p.customer {
        Customer::filter(Customer::id.eq(Id::new(c)))
            .change()
            .set(Customer::orders_count, Customer::orders_count + 1)
            .set(Customer::updated_at, now_ts())
            .update_all()
            .on(tx)
            .await?;
    }
    Ok(order_id)
}

/// The commerce.18 result shape of order `id`.
async fn load_placed(_db: &Db, id: i64) -> Value {
    let o = Order::find(Id::new(id)).await.unwrap();
    let lines = LineItem::filter(LineItem::order_id.eq(o.id))
        .order(LineItem::sku.asc())
        .all()
        .await
        .unwrap();
    let allocs = StockMovement::query()
        .joins(StockMovement::inventory_level)
        .join_on::<Variant, _, _>(Variant::id.eq(InventoryLevel::variant_id))
        .join_on::<Warehouse, _, _>(Warehouse::id.eq(InventoryLevel::warehouse_id))
        .filter(StockMovement::order_id.eq(o.id) & StockMovement::reason.eq("reserve"))
        .group((Variant::sku, Warehouse::code, Warehouse::priority))
        .select((Variant::sku, Warehouse::code, sum(StockMovement::delta)))
        .order((Variant::sku.asc(), Warehouse::priority.asc()))
        .all()
        .await
        .unwrap();
    json!({
        "number": o.number, "status": o.status, "subtotal": m(o.subtotal), "discount_total": m(o.discount_total),
        "shipping_total": m(o.shipping_total), "tax_total": m(o.tax_total), "total": m(o.total),
        "lines": lines.iter().map(|l| json!({
            "sku": l.sku, "quantity": l.quantity, "unit_price": m(l.unit_price), "discount_amount": m(l.discount_amount),
            "line_total": m(l.line_total), "tax_amount": m(l.tax_amount)})).collect::<Vec<_>>(),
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
            let id = Order::filter(Order::idempotency_key.eq(p.key.clone()))
                .select(Order::id)
                .one()
                .await?;
            Ok(load_placed(db, *id.get()).await)
        }
        Err(e) => Err(e),
    }
}

fn out(r: R<Value>) -> Value {
    r.unwrap_or_else(|e| e.json())
}

// ---------------------------------------------------------------- 17-20

pub async fn s17(db: &Db) -> Value {
    async fn create(_db: &Db, raw_email: &str) -> Value {
        let email = raw_email.trim().to_lowercase();
        let r = Customer::new()
            .set(Customer::email, email.clone())
            .set(Customer::first_name, Some("Jane".to_string()))
            .set(Customer::last_name, None)
            .set(Customer::phone, None)
            .set(Customer::accepts_marketing, false)
            .set(Customer::default_address_id, None)
            .set(Customer::orders_count, 0)
            .set(Customer::total_spent, Decimal::ZERO)
            .create()
            .await;
        match r {
            Ok(c) => json!({"id": c.id.get(), "email": email}),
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
    let n = Order::filter(Order::idempotency_key.eq(p.key.clone()))
        .count()
        .await
        .unwrap();
    json!({"first_number": first["number"], "second_number": second["number"], "orders_with_key": n})
}

async fn reserved(_db: &Db, level: i64) -> i64 {
    i64::from(InventoryLevel::find(Id::new(level)).await.unwrap().reserved)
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
    let n = Order::filter(Order::idempotency_key.eq("dup-key"))
        .count()
        .await
        .unwrap();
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
async fn payment_of<E: Executor>(_db: &E, order: i64, kind: &str) -> R<Option<(i64, String)>> {
    let row = Payment::filter(
        Payment::order_id.eq(Id::new(order))
            & Payment::kind.eq(kind.to_string())
            & Payment::status.eq("succeeded".to_string()),
    )
    .order(Payment::id.asc())
    .select((Payment::id, Payment::gateway))
    .first()
    .await?;
    Ok(row.map(|(id, g)| (*id.get(), g)))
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
    Payment::new()
        .set(Payment::order_id, Id::new(order))
        .set(Payment::kind, kind.to_string())
        .set(Payment::status, "succeeded".to_string())
        .set(Payment::amount, amount)
        .set(Payment::gateway, gateway.to_string())
        .set(Payment::gateway_ref, gateway_ref)
        .set(Payment::error_code, None)
        .set(Payment::parent_payment_id, parent.map(Id::new))
        .create()
        .on(tx)
        .await?;
    Ok(())
}

async fn capture(db: &Db, order: i64, loaded: i64, gateway_ref: &str) -> R<Value> {
    db.transaction_with(retry(), async |tx| -> R<()> {
        let o = Order::find(Id::new(order)).on(tx).await?;
        let (total, customer) = (o.total, o.customer_id);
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
        let n = Order::filter(Order::id.eq(Id::new(order)) & Order::lock_version.eq(loaded as i32))
            .change()
            .set(Order::status, "paid".to_string())
            .set(Order::updated_at, now_ts())
            .update_all()
            .on(tx)
            .await?;
        if n == 0 {
            return Err(Fail::Stale);
        }
        if let Some(c) = customer {
            Customer::filter(Customer::id.eq(c))
                .change()
                .set(Customer::total_spent, Customer::total_spent + total)
                .set(Customer::updated_at, now_ts())
                .update_all()
                .on(tx)
                .await?;
        }
        Ok(())
    })
    .await?;
    let o = Order::find(Id::new(order)).await?;
    let spent = match o.customer_id {
        Some(c) => m(Customer::find(c).await?.total_spent),
        None => Value::Null,
    };
    Ok(
        json!({"status": o.status, "lock_version": i64::from(o.lock_version), "customer_total_spent": spent}),
    )
}

async fn lock_version(_db: &Db, order: i64) -> i64 {
    i64::from(Order::find(Id::new(order)).await.unwrap().lock_version)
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

async fn captured_total<E: Executor>(_db: &E, order: i64) -> R<Decimal> {
    Ok(Payment::filter(
        Payment::order_id.eq(Id::new(order))
            & Payment::kind.eq("capture".to_string())
            & Payment::status.eq("succeeded".to_string()),
    )
    .sum(Payment::amount)
    .await?
    .unwrap_or(Decimal::ZERO))
}

/// Refund `amount` of the order inside `tx`; returns (status, refunded_total).
async fn refund_tx<E: Primary>(tx: &E, order: i64, amount: Decimal) -> R<(String, Decimal)> {
    let o = Order::find(Id::new(order)).on(tx).await?;
    let (total, refunded, customer) = (o.total, o.refunded_total, o.customer_id);
    let captured = captured_total(tx, order).await?;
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
    o.change()
        .set(Order::refunded_total, new_refunded)
        .set(Order::status, status.to_string())
        .update()
        .on(tx)
        .await?;
    if let Some(c) = customer {
        Customer::filter(Customer::id.eq(c))
            .change()
            .set(Customer::total_spent, Customer::total_spent - amount)
            .set(Customer::updated_at, now_ts())
            .update_all()
            .on(tx)
            .await?;
    }
    Ok((status.to_string(), new_refunded))
}

async fn refund(db: &Db, order: i64, amount: Decimal) -> R<(String, Decimal)> {
    db.transaction_with(retry(), async |tx| refund_tx(tx, order, amount).await)
        .await
}

async fn remaining_refund(db: &Db, order: i64) -> Decimal {
    let c = captured_total(db, order).await.unwrap();
    c - Order::find(Id::new(order)).await.unwrap().refunded_total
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
            let lines = LineItem::filter(
                LineItem::order_id.eq(Id::new(4)) & LineItem::variant_id.is_not_null(),
            )
            .order(LineItem::id.asc())
            .all()
            .on(tx)
            .await?;
            let mut restocked = Vec::new();
            for li in lines {
                let Some(variant) = li.variant_id else {
                    continue;
                };
                let Some((level, wh)) = InventoryLevel::query()
                    .joins(InventoryLevel::warehouse)
                    .filter(InventoryLevel::variant_id.eq(variant) & Warehouse::active.eq(true))
                    .order((
                        Warehouse::priority.asc(),
                        InventoryLevel::warehouse_id.asc(),
                    ))
                    .select((InventoryLevel::id, Warehouse::code))
                    .first()
                    .on(tx)
                    .await?
                else {
                    continue;
                };
                StockMovement::new()
                    .set(StockMovement::inventory_level_id, level)
                    .set(StockMovement::delta, li.quantity)
                    .set(StockMovement::reason, "return".to_string())
                    .set(StockMovement::order_id, Some(Id::new(4)))
                    .set(StockMovement::note, None)
                    .create()
                    .on(tx)
                    .await?;
                InventoryLevel::filter(InventoryLevel::id.eq(level))
                    .change()
                    .set(
                        InventoryLevel::on_hand,
                        InventoryLevel::on_hand + li.quantity,
                    )
                    .set(InventoryLevel::updated_at, now_ts())
                    .update_all()
                    .on(tx)
                    .await?;
                restocked.push(
                    json!({"sku": li.sku, "warehouse": wh, "quantity": i64::from(li.quantity)}),
                );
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
    let net = || {
        sum(case()
            .when(
                StockMovement::reason.in_list(["reserve".to_string(), "release".to_string()]),
                StockMovement::delta,
            )
            .otherwise(0))
    };
    let rows = StockMovement::query()
        .joins(StockMovement::inventory_level)
        .join_on::<Variant, _, _>(Variant::id.eq(InventoryLevel::variant_id))
        .join_on::<Warehouse, _, _>(Warehouse::id.eq(InventoryLevel::warehouse_id))
        .filter(StockMovement::order_id.eq(Id::new(order)))
        .group((InventoryLevel::id, Variant::sku, Warehouse::code))
        .having(net().gt(0))
        .select((InventoryLevel::id, Variant::sku, Warehouse::code, net()))
        .order(InventoryLevel::id.asc())
        .all()
        .on(tx)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(l, s, w, q)| (*l.get(), s, w, q.map_or(0, i64::from)))
        .collect())
}

async fn movement<E: Primary>(
    tx: &E,
    level: i64,
    delta: i64,
    reason: &str,
    order: Option<i64>,
) -> R<()> {
    StockMovement::new()
        .set(StockMovement::inventory_level_id, Id::new(level))
        .set(StockMovement::delta, delta as i32)
        .set(StockMovement::reason, reason.to_string())
        .set(StockMovement::order_id, order.map(Id::new))
        .set(StockMovement::note, None)
        .create()
        .on(tx)
        .await?;
    Ok(())
}

/// The cancellation of commerce.28 inside `tx`.
async fn cancel_tx<E: Primary>(tx: &E, order: i64) -> R<Vec<Value>> {
    let o = Order::find(Id::new(order)).on(tx).await?;
    if o.status != "pending" {
        return Err(Fail::Validation);
    }
    let (total, customer) = (o.total, o.customer_id);
    o.change()
        .set(Order::status, "cancelled".to_string())
        .set(Order::cancelled_at, Some(now_ts()))
        .update()
        .on(tx)
        .await?;
    let mut released = Vec::new();
    for (level, sku, wh, q) in outstanding(tx, order).await? {
        movement(tx, level, -q, "release", Some(order)).await?;
        InventoryLevel::filter(InventoryLevel::id.eq(Id::new(level)))
            .change()
            .set(
                InventoryLevel::reserved,
                InventoryLevel::reserved - q as i32,
            )
            .set(InventoryLevel::updated_at, now_ts())
            .update_all()
            .on(tx)
            .await?;
        released.push(json!({"sku": sku, "warehouse": wh, "quantity": q}));
    }
    if let Some((auth, gateway)) = payment_of(tx, order, "authorization").await? {
        insert_payment(tx, order, "void", total, &gateway, None, Some(auth)).await?;
    }
    if let Some(c) = customer {
        Customer::filter(Customer::id.eq(c))
            .change()
            .set(Customer::orders_count, Customer::orders_count - 1)
            .set(Customer::updated_at, now_ts())
            .update_all()
            .on(tx)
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
            let status = Order::find(Id::new(1)).await.unwrap().status;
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
                movement(tx, level, -q, "ship", Some(2)).await?;
                movement(tx, level, -q, "release", Some(2)).await?;
                movements += 2;
                InventoryLevel::filter(InventoryLevel::id.eq(Id::new(level)))
                    .change()
                    .set(InventoryLevel::on_hand, InventoryLevel::on_hand - q as i32)
                    .set(
                        InventoryLevel::reserved,
                        InventoryLevel::reserved - q as i32,
                    )
                    .set(InventoryLevel::updated_at, now_ts())
                    .update_all()
                    .on(tx)
                    .await?;
            }
            let o = Order::find(Id::new(2)).on(tx).await?;
            o.change()
                .set(Order::status, "fulfilled".to_string())
                .update()
                .on(tx)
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

/// 31 (PostgreSQL): two transactions take levels 3 and 5 in opposite order; the deadlock victim
/// is retried whole (CONVENTIONS section 9). Only the first attempt waits at the barrier.
pub async fn s31(db: &Db) -> Value {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let barrier = Arc::new(Barrier::new(2));
    let attempts = Arc::new(AtomicUsize::new(0));
    let results = tokio::task::LocalSet::new()
        .run_until(async {
            let mut tasks = Vec::new();
            for (first, second) in [(3i64, 5i64), (5, 3)] {
                let (db, barrier, attempts) = (db.clone(), barrier.clone(), attempts.clone());
                tasks.push(tokio::task::spawn_local(async move {
                    let tries = AtomicUsize::new(0);
                    let r: R<()> = db
                        .transaction_with(retry(), async |tx| {
                            let n = tries.fetch_add(1, Ordering::SeqCst);
                            attempts.fetch_add(1, Ordering::SeqCst);
                            for (k, level) in [first, second].into_iter().enumerate() {
                                InventoryLevel::filter(InventoryLevel::id.eq(Id::new(level)))
                                    .change()
                                    .set(InventoryLevel::on_hand, InventoryLevel::on_hand + 1)
                                    .set(InventoryLevel::updated_at, now_ts())
                                    .update_all()
                                    .on(tx)
                                    .await?;
                                if k == 0 && n == 0 {
                                    barrier.wait().await;
                                }
                            }
                            Ok(())
                        })
                        .await;
                    r
                }));
            }
            let mut out = Vec::new();
            for t in tasks {
                out.push(t.await.unwrap());
            }
            out
        })
        .await;
    let committed = results.iter().filter(|r| r.is_ok()).count();
    // The four adjust movements are written after the race, in a fixed order: their ids must not
    // depend on which transaction was the deadlock victim.
    for level in [3, 3, 5, 5] {
        movement(db, level, 1, "adjust", None).await.ok();
    }
    json!({"committed": committed, "deadlocks_observed": attempts.load(Ordering::SeqCst) - 2})
}

/// 33 (PostgreSQL): T1 holds `FOR UPDATE` on level 1; T2's `FOR UPDATE NOWAIT` fails at once.
pub async fn s33(db: &Db) -> Value {
    let (ready_tx, ready_rx) = tokio::sync::oneshot::channel::<()>();
    let (done_tx, done_rx) = tokio::sync::oneshot::channel::<()>();
    tokio::task::LocalSet::new()
        .run_until(async {
            let holder = {
                let db = db.clone();
                tokio::task::spawn_local(async move {
                    let (ready_tx, done_rx) = (
                        std::sync::Mutex::new(Some(ready_tx)),
                        std::sync::Mutex::new(Some(done_rx)),
                    );
                    db.transaction(async |tx| {
                        InventoryLevel::query()
                            .lock()
                            .find(Id::new(1))
                            .on(tx)
                            .await?;
                        if let Some(t) = ready_tx.lock().unwrap().take() {
                            let _ = t.send(());
                        }
                        let rx = done_rx.lock().unwrap().take();
                        if let Some(rx) = rx {
                            let _ = rx.await;
                        }
                        Ok::<_, Fail>(())
                    })
                    .await
                })
            };
            ready_rx.await.unwrap();
            let t2: R<_> = db
                .transaction(async |tx| {
                    Ok(InventoryLevel::query()
                        .lock()
                        .nowait()
                        .find(Id::new(1))
                        .on(tx)
                        .await?)
                })
                .await;
            let _ = done_tx.send(());
            holder.await.unwrap().ok();
            match t2 {
                Ok(_) => json!({"t2": "locked"}),
                Err(Fail::Db(e)) => json!({"t2": {"error": e.label()}}),
                Err(e) => json!({"t2": e.json()}),
            }
        })
        .await
}

pub async fn s32(db: &Db) -> Value {
    let r: R<(i64, i64)> = db
        .transaction_with(retry(), async |tx| {
            let lv = InventoryLevel::find(Id::new(1)).on(tx).await?;
            let (on_hand, reserved) = (i64::from(lv.on_hand), i64::from(lv.reserved));
            if 7 < reserved {
                return Err(Fail::Validation);
            }
            let delta = 7 - on_hand;
            if delta != 0 {
                movement(tx, 1, delta, "adjust", None).await?;
                InventoryLevel::filter(InventoryLevel::id.eq(Id::new(1)))
                    .change()
                    .set(InventoryLevel::on_hand, 7)
                    .set(InventoryLevel::updated_at, now_ts())
                    .update_all()
                    .on(tx)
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

pub async fn s34(_db: &Db) -> Value {
    let scope =
        || Product::filter(Product::status.eq("active") & Product::vendor.eq("Acme Apparel"));
    let updated = scope()
        .change()
        .set(
            Product::price,
            round(Product::price * Decimal::new(1075, 3), 2),
        )
        .set(Product::updated_at, now_ts())
        .update_all()
        .await
        .unwrap();
    let sum = scope()
        .sum(Product::price)
        .await
        .unwrap()
        .unwrap_or(Decimal::ZERO);
    json!({"updated": updated, "price_sum": m(sum)})
}

pub async fn s35(_db: &Db) -> Value {
    let skus: Vec<String> = (0..50).map(|n| format!("SKU-UP-{n:02}")).collect();
    let existing = Variant::filter(Variant::sku.in_list(skus.clone()))
        .count()
        .await
        .unwrap() as usize;
    let rows = skus.iter().enumerate().map(|(n, sku)| {
        Variant::new()
            .set(Variant::product_id, Id::new(8))
            .set(Variant::sku, sku.clone())
            .set(Variant::title, format!("Imported {n}"))
            .set(
                Variant::price_override,
                Some(Decimal::from(n as i64) + dec("0.99")),
            )
            .set(Variant::position, 100 + n as i32)
            .set(Variant::weight_grams, None)
            .set(Variant::barcode, None)
            .set(Variant::discontinued_at, None)
    });
    Variant::upsert_all(rows)
        .on_conflict(Variant::sku)
        .update((Variant::title, Variant::price_override))
        .run()
        .await
        .unwrap();
    json!({"inserted": 50 - existing, "updated": existing})
}

pub async fn s36(db: &Db) -> Value {
    let r: R<()> = db
        .transaction_with(retry(), async |tx| {
            Order::filter(Order::customer_id.eq(Id::new(4)))
                .change()
                .set(Order::customer_id, Id::new(3))
                .keep_version()
                .update_all()
                .on(tx)
                .await?;
            Address::filter(Address::customer_id.eq(Id::new(4)))
                .change()
                .set(Address::customer_id, Id::new(3))
                .update_all()
                .on(tx)
                .await?;
            let mine = || Order::filter(Order::customer_id.eq(Id::new(3)));
            let count = mine()
                .filter(Order::status.ne("cancelled"))
                .count()
                .on(tx)
                .await?;
            let spent = mine()
                .filter(Order::status.in_list([
                    "paid",
                    "fulfilled",
                    "partially_refunded",
                    "refunded",
                ]))
                .sum(Order::total - Order::refunded_total)
                .on(tx)
                .await?
                .unwrap_or(Decimal::ZERO)
                .round_dp(2);
            Customer::filter(Customer::id.eq(Id::new(3)))
                .change()
                .set(Customer::orders_count, count as i32)
                .set(Customer::total_spent, spent)
                .set(Customer::updated_at, now_ts())
                .update_all()
                .on(tx)
                .await?;
            Customer::filter(Customer::id.eq(Id::new(4)))
                .delete_all()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    if let Err(e) = r {
        return e.json();
    }
    let c = Customer::find(Id::new(3)).await.unwrap();
    let addresses = Address::filter(Address::customer_id.eq(Id::new(3)))
        .count()
        .await
        .unwrap();
    json!({"orders_count": c.orders_count, "total_spent": m(c.total_spent), "addresses": addresses})
}

pub async fn s37(db: &Db) -> Value {
    let r: R<(i64, i64, i64)> = db
        .transaction_with(retry(), async |tx| {
            let levels_of = || InventoryLevel::filter(InventoryLevel::variant_id.eq(Id::new(10)));
            if levels_of()
                .filter(InventoryLevel::on_hand.gt(0))
                .count()
                .on(tx)
                .await?
                > 0
            {
                return Err(Fail::Validation);
            }
            let lines = LineItem::filter(LineItem::variant_id.eq(Id::new(10)))
                .count()
                .on(tx)
                .await?;
            let levels = levels_of().count().on(tx).await?;
            let movements = StockMovement::filter(
                StockMovement::inventory_level_id.in_query(levels_of().select(InventoryLevel::id)),
            )
            .count()
            .on(tx)
            .await?;
            Variant::filter(Variant::id.eq(Id::new(10)))
                .delete_all()
                .on(tx)
                .await?;
            Ok((lines as i64, levels as i64, movements as i64))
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
    let level = InventoryLevel::query()
        .joins(InventoryLevel::variant)
        .joins(InventoryLevel::warehouse)
        .filter(Variant::sku.eq(sku) & Warehouse::code.eq(wh))
        .first()
        .on(sp)
        .await?
        .ok_or(Fail::NotFound)?;
    movement(sp, *level.id.get(), qty, "receive", None).await?;
    InventoryLevel::filter(InventoryLevel::id.eq(level.id))
        .change()
        .set(
            InventoryLevel::on_hand,
            InventoryLevel::on_hand + qty as i32,
        )
        .set(InventoryLevel::updated_at, now_ts())
        .update_all()
        .on(sp)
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

pub async fn s42(_db: &Db) -> Value {
    let run = |reasons: [&'static str; 4]| {
        sum(case()
            .when(StockMovement::reason.in_list(reasons), StockMovement::delta)
            .otherwise(0))
        .over(Window::new().order((StockMovement::created_at, StockMovement::id)))
    };
    let rows = StockMovement::filter(StockMovement::inventory_level_id.eq(Id::new(5)))
        .select((
            StockMovement::id,
            StockMovement::reason,
            StockMovement::delta,
            run(["receive", "ship", "adjust", "return"]),
            run(["reserve", "release", "release", "release"]),
        ))
        .order((StockMovement::created_at, StockMovement::id))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(id, reason, delta, on_hand, reserved)| {
                json!({"id": id.get(), "reason": reason, "delta": delta,
                       "on_hand_after": on_hand, "reserved_after": reserved})
            })
            .collect(),
    )
}

pub async fn s43(db: &Db) -> Value {
    let cutoff = now_ts() - chrono::Duration::days(7);
    let (mut batches, mut cancelled) = (0, 0);
    loop {
        let ids: Vec<Id<Order>> =
            Order::filter(Order::status.eq("pending") & Order::placed_at.lt(cutoff))
                .filter(not_exists(Payment::query().correlate::<Order>().filter(
                    Payment::order_id.eq(Order::id) & Payment::status.eq("succeeded"),
                )))
                .order(Order::id)
                .limit(200)
                .select(Order::id)
                .all()
                .await
                .unwrap();
        if ids.is_empty() {
            break;
        }
        batches += 1;
        let r: R<()> = db
            .transaction_with(retry(), async |tx| {
                for id in &ids {
                    cancel_tx(tx, *id.get()).await?;
                }
                Ok(())
            })
            .await;
        r.unwrap();
        cancelled += ids.len();
    }
    json!({"batches": batches, "cancelled": cancelled})
}

pub async fn s44(_db: &Db) -> Value {
    let (mut rows, mut last) = (0u64, 0i64);
    let mut hasher = Sha256::new();
    loop {
        let page = Customer::filter(Customer::id.gt(Id::<Customer>::new(last)))
            .order(Customer::id.asc())
            .limit(1000)
            .all()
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

pub async fn s45(_db: &Db) -> Value {
    let counts: BTreeMap<i64, i64> = Order::filter(Order::status.ne("cancelled"))
        .group(Order::customer_id)
        .select((Order::customer_id, count()))
        .all()
        .await
        .unwrap()
        .into_iter()
        .filter_map(|(c, n)| c.map(|c| (*c.get(), n)))
        .collect();
    let spent: BTreeMap<i64, Decimal> = Order::filter(Order::status.in_list([
        "paid",
        "fulfilled",
        "partially_refunded",
        "refunded",
    ]))
    .group(Order::customer_id)
    .select((
        Order::customer_id,
        sum(Order::total - Order::refunded_total),
    ))
    .all()
    .await
    .unwrap()
    .into_iter()
    .filter_map(|(c, t)| c.map(|c| (*c.get(), t.unwrap_or(Decimal::ZERO))))
    .collect();
    let customers = Customer::query().order(Customer::id).all().await.unwrap();
    let want = |c: &Customer| {
        let id = *c.id.get();
        (
            counts.get(&id).copied().unwrap_or(0),
            spent.get(&id).copied().unwrap_or(Decimal::ZERO).round_dp(2),
        )
    };
    let mismatched = |cs: &[Customer]| {
        cs.iter()
            .filter(|c| {
                let (n, t) = want(c);
                i64::from(c.orders_count) != n || (c.total_spent - t).abs() > dec("0.005")
            })
            .count()
    };
    let before = mismatched(&customers);
    for c in &customers {
        let (n, t) = want(c);
        Customer::filter(Customer::id.eq(c.id))
            .change()
            .set(Customer::orders_count, n as i32)
            .set(Customer::total_spent, t)
            .update_all()
            .await
            .unwrap();
    }
    let updated = Customer::query().count().await.unwrap();
    let after_rows = Customer::query().order(Customer::id).all().await.unwrap();
    json!({"mismatched_before": before, "updated": updated, "mismatched_after": mismatched(&after_rows)})
}
