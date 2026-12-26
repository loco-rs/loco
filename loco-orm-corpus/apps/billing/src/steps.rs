//! Workload steps B01..B31 (SPEC section 6). Each returns the JSON `value` the SPEC defines.
//! Aggregates run in the database (D865); app code formats and applies the section 3 arithmetic.

use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use loco_orm::sql::*;
use loco_orm::{AsDbError, Lockable, Primary, TxOptions};
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::now;
use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("B01", |db| Box::pin(b01(db))),
    ("B02", |db| Box::pin(b02(db))),
    ("B03", |db| Box::pin(b03(db))),
    ("B04", |db| Box::pin(b04(db))),
    ("B05", |db| Box::pin(b05(db))),
    ("B06", |db| Box::pin(b06(db))),
    ("B07", |db| Box::pin(b07(db))),
    ("B08", |db| Box::pin(b08(db))),
    ("B09", |db| Box::pin(b09(db))),
    ("B10", |db| Box::pin(b10(db))),
    ("B11", |db| Box::pin(b11(db))),
    ("B12", |db| Box::pin(b12(db))),
    ("B13", |db| Box::pin(b13(db))),
    ("B14", |db| Box::pin(b14(db))),
    ("B15", |db| Box::pin(b15(db))),
    ("B16", |db| Box::pin(b16(db))),
    ("B17", |db| Box::pin(b17(db))),
    ("B18", |db| Box::pin(b18(db))),
    ("B19", |db| Box::pin(b19(db))),
    ("B20", |db| Box::pin(b20(db))),
    ("B21", |db| Box::pin(b21(db))),
    ("B22", |db| Box::pin(b22(db))),
    ("B23", |db| Box::pin(b23(db))),
    ("B24", |db| Box::pin(b24(db))),
    ("B25", |db| Box::pin(b25(db))),
    ("B26", |db| Box::pin(b26(db))),
    ("B27", |db| Box::pin(b27(db))),
    ("B28", |db| Box::pin(b28(db))),
    ("B29", |db| Box::pin(b29(db))),
    ("B30", |db| Box::pin(b30(db))),
    ("B31", |db| Box::pin(b31(db))),
];

// ---------------------------------------------------------------- helpers

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn money(d: Decimal) -> String {
    dec(d, 2)
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn at(s: &str) -> Timestamp {
    s.parse().expect("timestamp")
}

fn day(s: &str) -> Date {
    Date::parse_from_str(s, "%Y-%m-%d").unwrap()
}

fn dd(s: &str) -> Decimal {
    s.parse().expect("decimal")
}

fn z(v: Option<Decimal>) -> Decimal {
    v.unwrap_or(Decimal::ZERO)
}

fn tid(n: i64) -> Id<Tenant> {
    Id::new(n)
}

fn round2(d: Decimal) -> Decimal {
    d.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

fn cents(d: Decimal) -> i64 {
    (d * Decimal::from(100)).round().to_i64().expect("cents")
}

/// SPEC section 3 `prorate`: integer cents, half away from zero.
fn prorate(amount: Decimal, rem: i64, total_days: i64) -> Decimal {
    let n = cents(amount) * rem;
    let q = (2 * n.abs() + total_days) / (2 * total_days);
    Decimal::new(n.signum() * q, 2)
}

/// SPEC section 3 `tax`: 8.25 percent, integer cents, half away from zero.
fn tax_of(subtotal: Decimal) -> Decimal {
    let c = cents(subtotal);
    let q = (2 * c.abs() * 825 + 10000) / 20000;
    Decimal::new(c.signum() * q, 2)
}

/// SPEC section 3 `line`: the exact product rounded to cents.
fn line(quantity: Decimal, unit_price: Decimal) -> Decimal {
    round2(quantity * unit_price)
}

/// A step's error: a database error, or an application abort with its label.
#[derive(Debug)]
enum E {
    Db(Error),
    Abort(&'static str),
}

impl From<Error> for E {
    fn from(e: Error) -> Self {
        Self::Db(e)
    }
}

impl AsDbError for E {
    fn as_db_error(&self) -> Option<&Error> {
        match self {
            Self::Db(e) => Some(e),
            Self::Abort(_) => None,
        }
    }
}

impl E {
    fn label(&self) -> &'static str {
        match self {
            Self::Db(e) => e.label(),
            Self::Abort(l) => l,
        }
    }
}

/// An executor a write step can run on: a transaction or a savepoint.
trait Tx: Executor + Primary + Lockable {}
impl<T: Executor + Primary + Lockable> Tx for T {}

fn imm() -> TxOptions {
    TxOptions::new().immediate()
}

/// `"ok"` or the error label.
fn label_of<T>(r: Result<T, E>) -> String {
    match r {
        Ok(_) => "ok".to_string(),
        Err(e) => e.label().to_string(),
    }
}

/// `"ok"` or `{"error": label}`.
fn outcome<T>(r: Result<T, Error>) -> Value {
    match r {
        Ok(_) => json!("ok"),
        Err(e) => json!({"error": e.label()}),
    }
}

fn not_found() -> Value {
    json!({"error": "not_found"})
}

async fn plan_by_code(tx: &impl Tx, code: &str) -> Result<Plan, Error> {
    Plan::filter(Plan::code.eq(code)).sole().on(tx).await
}

async fn invoice_by_number(tx: &impl Tx, tenant: i64, number: &str) -> Result<Invoice, Error> {
    Invoice::filter(Invoice::tenant_id.eq(tid(tenant)) & Invoice::number.eq(number))
        .sole()
        .on(tx)
        .await
}

#[allow(clippy::too_many_arguments)]
async fn new_invoice(
    tx: &impl Tx,
    tenant: i64,
    subscription: Option<i64>,
    number: &str,
    status: &str,
    period: (&str, &str),
    issued_at: Option<Timestamp>,
    due_on: Option<&str>,
) -> Result<Invoice, Error> {
    Invoice::new()
        .set(Invoice::tenant_id, tid(tenant))
        .set(Invoice::subscription_id, subscription.map(Id::new))
        .set(Invoice::number, number.to_string())
        .set(Invoice::status, status.to_string())
        .set(Invoice::period_start, day(period.0))
        .set(Invoice::period_end, day(period.1))
        .set(Invoice::subtotal, Decimal::ZERO)
        .set(Invoice::tax, Decimal::ZERO)
        .set(Invoice::total, Decimal::ZERO)
        .set(Invoice::issued_at, issued_at)
        .set(Invoice::due_on, due_on.map(day))
        .create()
        .on(tx)
        .await
}

async fn new_item(
    tx: &impl Tx,
    invoice: &Invoice,
    kind: &str,
    description: &str,
    quantity: Decimal,
    unit_price: Decimal,
    amount: Decimal,
) -> Result<InvoiceItem, Error> {
    InvoiceItem::new()
        .set(InvoiceItem::tenant_id, invoice.tenant_id)
        .set(InvoiceItem::invoice_id, invoice.id)
        .set(InvoiceItem::kind, kind.to_string())
        .set(InvoiceItem::description, description.to_string())
        .set(InvoiceItem::quantity, quantity)
        .set(InvoiceItem::unit_price, unit_price)
        .set(InvoiceItem::amount, amount)
        .create()
        .on(tx)
        .await
}

/// subtotal = database sum of the items, then tax and total (section 3).
async fn finish_invoice(tx: &impl Tx, invoice: Invoice) -> Result<Invoice, Error> {
    let subtotal = round2(z(InvoiceItem::filter(
        InvoiceItem::tenant_id.eq(invoice.tenant_id) & InvoiceItem::invoice_id.eq(invoice.id),
    )
    .sum(InvoiceItem::amount)
    .on(tx)
    .await?));
    let tax = tax_of(subtotal);
    invoice
        .change()
        .set(Invoice::subtotal, subtotal)
        .set(Invoice::tax, tax)
        .set(Invoice::total, subtotal + tax)
        .update()
        .on(tx)
        .await
}

async fn credit(tx: &impl Tx, tenant: i64, amount: Decimal, reason: &str) -> Result<Credit, Error> {
    Credit::new()
        .set(Credit::tenant_id, tid(tenant))
        .set(Credit::amount, amount)
        .set(Credit::reason, reason.to_string())
        .create()
        .on(tx)
        .await
}

async fn credit_balance(_db: &impl Executor, tenant: i64) -> Result<Decimal, Error> {
    Ok(round2(z(Credit::filter(Credit::tenant_id.eq(tid(tenant)))
        .sum(Credit::amount)
        .await?)))
}

fn item_json(i: &InvoiceItem) -> Value {
    json!({"kind": i.kind, "description": i.description, "quantity": dec(i.quantity, 3),
           "unit_price": dec(i.unit_price, 4), "amount": money(i.amount)})
}

/// Overage per section 3: (used, overage_units, overage_amount).
fn overage(used: Decimal, included: Decimal, unit: Option<Decimal>) -> (Decimal, Decimal, Decimal) {
    let used = used.round_dp_with_strategy(3, RoundingStrategy::MidpointAwayFromZero);
    let units = (used - included).max(Decimal::ZERO);
    let amount = unit.map_or(Decimal::ZERO, |u| line(units, u));
    (used, units, amount)
}

fn feb() -> (Timestamp, Timestamp) {
    (at("2026-02-01T00:00:00Z"), at("2026-03-01T00:00:00Z"))
}

// ---------------------------------------------------------------- reads

/// B01 tenant_directory: live tenants with their non-canceled subscription (left joins).
async fn b01(_db: &Db) -> Value {
    type Row = (String, String, String, Option<String>, Option<i32>);
    let rows: Vec<Row> = Tenant::query()
        .left_join_on::<Subscription, _, _>(
            Subscription::tenant_id.eq(Tenant::id) & Subscription::status.ne("canceled"),
        )
        .left_join_on::<Plan, _, _>(Plan::id.eq(Subscription::plan_id))
        .select((
            Tenant::slug,
            Tenant::name,
            Tenant::status,
            Plan::code,
            Subscription::seats,
        ))
        .order(Tenant::slug)
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(slug, name, status, plan, seats)| {
                json!({"slug": slug, "name": name, "status": status, "plan": plan, "seats": seats})
            })
            .collect(),
    )
}

/// B02 plan_catalog: NULL placement stated.
async fn b02(_db: &Db) -> Value {
    let rows = Plan::query()
        .order((Plan::usage_unit_price.asc().nulls_first(), Plan::code.asc()))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|p| {
                json!({"code": p.code, "price": money(p.price),
                       "usage_unit_price": p.usage_unit_price.map(|u| dec(u, 4)),
                       "included_units": dec(p.included_units, 3), "active": p.active})
            })
            .collect(),
    )
}

/// Non-canceled subscriptions of live tenants joined to their plan, grouped by plan code.
async fn mrr_rows(_db: &impl Executor) -> Vec<(String, i64, i64, Decimal)> {
    type Row = (String, i64, Option<i64>, Option<Decimal>);
    let rows: Vec<Row> = Subscription::query()
        .join_on::<Tenant, _, _>(Tenant::id.eq(Subscription::tenant_id))
        .join_on::<Plan, _, _>(Plan::id.eq(Subscription::plan_id))
        .filter(Subscription::status.ne("canceled") & Tenant::deleted_at.is_null())
        .group(Plan::code)
        .select((
            Plan::code,
            count(),
            sum(Subscription::seats),
            sum(Plan::price),
        ))
        .all()
        .await
        .unwrap();
    let mut out: Vec<(String, i64, i64, Decimal)> = rows
        .into_iter()
        .map(|(code, n, seats, mrr)| (code, n, seats.unwrap_or(0), round2(z(mrr))))
        .collect();
    out.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0)));
    out
}

async fn total_mrr(_db: &impl Executor) -> Decimal {
    let total: Option<Decimal> = Subscription::query()
        .join_on::<Tenant, _, _>(Tenant::id.eq(Subscription::tenant_id))
        .join_on::<Plan, _, _>(Plan::id.eq(Subscription::plan_id))
        .filter(Subscription::status.ne("canceled") & Tenant::deleted_at.is_null())
        .sum(Plan::price)
        .await
        .unwrap();
    round2(z(total))
}

/// B03 mrr_by_plan.
async fn b03(db: &Db) -> Value {
    let rows = mrr_rows(db).await;
    json!({
        "plans": rows.iter().map(|(plan, n, seats, mrr)| json!({
            "plan": plan, "subscriptions": n, "seats": seats, "mrr": money(*mrr)
        })).collect::<Vec<_>>(),
        "total_mrr": money(total_mrr(db).await),
    })
}

/// B04 usage_rollup: tenant 1, February 2026, grouped by metric.
async fn b04(_db: &Db) -> Value {
    let (from, to) = feb();
    type Row = (
        String,
        i64,
        Option<Decimal>,
        Option<Timestamp>,
        Option<Timestamp>,
    );
    let rows: Vec<Row> = UsageEvent::filter(
        UsageEvent::tenant_id.eq(tid(1))
            & UsageEvent::occurred_at.ge(from)
            & UsageEvent::occurred_at.lt(to),
    )
    .group(UsageEvent::metric)
    .select((
        UsageEvent::metric,
        count(),
        sum(UsageEvent::quantity),
        min(UsageEvent::occurred_at),
        max(UsageEvent::occurred_at),
    ))
    .order(UsageEvent::metric)
    .all()
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(metric, n, q, first, last)| {
                json!({"metric": metric, "events": n, "quantity": dec(z(q), 3),
                       "first_at": first.map(ts), "last_at": last.map(ts)})
            })
            .collect(),
    )
}

/// B05 usage_running_daily: grouped by UTC date, running total by a window over the sums.
async fn b05(_db: &Db) -> Value {
    let (from, to) = (at("2026-03-01T00:00:00Z"), at("2026-03-15T00:00:00Z"));
    let rows: Vec<(Date, Option<Decimal>, Option<Decimal>)> = UsageEvent::filter(
        UsageEvent::tenant_id.eq(tid(1))
            & UsageEvent::metric.eq("api_calls")
            & UsageEvent::occurred_at.ge(from)
            & UsageEvent::occurred_at.lt(to),
    )
    .group(date(UsageEvent::occurred_at))
    .select((
        date(UsageEvent::occurred_at),
        sum(UsageEvent::quantity),
        sum(sum(UsageEvent::quantity)).over(Window::new().order(date(UsageEvent::occurred_at))),
    ))
    .order(date(UsageEvent::occurred_at))
    .all()
    .await
    .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(d, q, r)| {
                json!({"day": d.to_string(), "quantity": dec(z(q), 3), "running": dec(z(r), 3)})
            })
            .collect(),
    )
}

/// B06 overage_by_tenant: February api_calls usage against the subscription's plan.
async fn b06(_db: &Db) -> Value {
    let (from, to) = feb();
    type Row = (Id<Tenant>, String, String, Decimal, Option<Decimal>);
    let subs: Vec<Row> = Tenant::query()
        .join_on::<Subscription, _, _>(
            Subscription::tenant_id.eq(Tenant::id) & Subscription::status.ne("canceled"),
        )
        .join_on::<Plan, _, _>(Plan::id.eq(Subscription::plan_id))
        .select((
            Tenant::id,
            Tenant::slug,
            Plan::code,
            Plan::included_units,
            Plan::usage_unit_price,
        ))
        .order(Tenant::slug)
        .all()
        .await
        .unwrap();
    let mut out = Vec::new();
    for (tenant, slug, plan, included, unit) in subs {
        let used: Option<Decimal> = UsageEvent::filter(
            UsageEvent::tenant_id.eq(tenant)
                & UsageEvent::metric.eq("api_calls")
                & UsageEvent::occurred_at.ge(from)
                & UsageEvent::occurred_at.lt(to),
        )
        .sum(UsageEvent::quantity)
        .await
        .unwrap();
        let Some(used) = used else { continue };
        let (used, units, amount) = overage(used, included, unit);
        out.push(json!({"tenant": slug, "plan": plan, "used": dec(used, 3),
                        "included": dec(included, 3), "overage_units": dec(units, 3),
                        "overage_amount": money(amount)}));
    }
    Value::Array(out)
}

/// B07 invoice_aging: open invoices of live tenants, three due-date buckets.
async fn b07(_db: &Db) -> Value {
    let today = day("2026-03-15");
    let cut = day("2026-02-13");
    let base = || {
        Invoice::query()
            .join_on::<Tenant, _, _>(Tenant::id.eq(Invoice::tenant_id))
            .filter(Invoice::status.eq("open") & Tenant::deleted_at.is_null())
    };
    let buckets = [
        ("current", Invoice::due_on.ge(today)),
        ("1-30", Invoice::due_on.lt(today) & Invoice::due_on.ge(cut)),
        ("31+", Invoice::due_on.lt(cut)),
    ];
    let mut out = Vec::new();
    for (name, cond) in buckets {
        let q = base().filter(cond);
        let n = q.clone().count().await.unwrap();
        let total = z(q.clone().sum(Invoice::total).await.unwrap());
        let paid = z(q.sum(Invoice::amount_paid).await.unwrap());
        out.push(json!({"bucket": name, "invoices": n, "outstanding": money(total - paid)}));
    }
    Value::Array(out)
}

/// B08 invoice_detail: tenant 1, INV-1-2026-02.
async fn b08(db: &Db) -> Value {
    let inv = invoice_by_number(db, 1, "INV-1-2026-02").await.unwrap();
    let items = InvoiceItem::filter(
        InvoiceItem::tenant_id.eq(inv.tenant_id) & InvoiceItem::invoice_id.eq(inv.id),
    )
    .order(InvoiceItem::id)
    .all()
    .await
    .unwrap();
    let items_sum = round2(z(InvoiceItem::filter(
        InvoiceItem::tenant_id.eq(inv.tenant_id) & InvoiceItem::invoice_id.eq(inv.id),
    )
    .sum(InvoiceItem::amount)
    .await
    .unwrap()));
    let payments =
        Payment::filter(Payment::tenant_id.eq(inv.tenant_id) & Payment::invoice_id.eq(inv.id))
            .count()
            .await
            .unwrap();
    json!({
        "number": inv.number, "status": inv.status, "issued_at": inv.issued_at.map(ts),
        "due_on": inv.due_on.map(|d| d.to_string()),
        "subtotal": money(inv.subtotal), "tax": money(inv.tax), "total": money(inv.total),
        "amount_paid": money(inv.amount_paid),
        "items": items.iter().map(item_json).collect::<Vec<_>>(),
        "items_sum": money(items_sum), "balanced": items_sum == inv.subtotal, "payments": payments,
    })
}

/// B09 credit_ledger: running total by a window sum.
async fn b09(db: &Db) -> Value {
    type Row = (Timestamp, String, Decimal, Option<Decimal>);
    let rows: Vec<Row> = Credit::filter(Credit::tenant_id.eq(tid(1)))
        .select((
            Credit::created_at,
            Credit::reason,
            Credit::amount,
            sum(Credit::amount)
                .over(Window::new().order((Credit::created_at.asc(), Credit::id.asc()))),
        ))
        .order((Credit::created_at.asc(), Credit::id.asc()))
        .all()
        .await
        .unwrap();
    json!({
        "rows": rows.iter().map(|(t, reason, amount, running)| json!({
            "created_at": ts(*t), "reason": reason, "amount": money(*amount),
            "running": money(z(*running))
        })).collect::<Vec<_>>(),
        "balance": money(credit_balance(db, 1).await.unwrap()),
    })
}

/// B10 invoices_null_order: three orderings with stated NULL placement.
async fn b10(_db: &Db) -> Value {
    let mine = || Invoice::filter(Invoice::tenant_id.eq(tid(1)));
    let a: Vec<String> = mine()
        .order((
            Invoice::issued_at.desc().nulls_first(),
            Invoice::number.asc(),
        ))
        .select(Invoice::number)
        .all()
        .await
        .unwrap();
    let b: Vec<String> = mine()
        .order((Invoice::due_on.asc().nulls_last(), Invoice::number.asc()))
        .select(Invoice::number)
        .all()
        .await
        .unwrap();
    let c: Vec<String> = mine()
        .order((
            Invoice::issued_at.asc().nulls_first(),
            Invoice::number.asc(),
        ))
        .select(Invoice::number)
        .all()
        .await
        .unwrap();
    json!({"issued_desc_nulls_first": a, "due_asc_nulls_last": b, "issued_asc_nulls_first": c})
}

/// B11 timestamp_boundaries: half-open windows at microsecond edges.
async fn b11(_db: &Db) -> Value {
    let windows = [
        (
            "w1",
            "2026-02-28T23:59:59.999999Z",
            "2026-03-01T00:00:00.000000Z",
        ),
        (
            "w2",
            "2026-03-01T00:00:00.000000Z",
            "2026-03-01T00:00:00.000001Z",
        ),
        (
            "w3",
            "2026-03-01T00:00:00.000001Z",
            "2026-03-01T00:00:00.000002Z",
        ),
    ];
    let mut out = Vec::new();
    for (name, from, to) in windows {
        let q = || {
            UsageEvent::filter(
                UsageEvent::tenant_id.eq(tid(2))
                    & UsageEvent::metric.eq("api_calls")
                    & UsageEvent::occurred_at.ge(at(from))
                    & UsageEvent::occurred_at.lt(at(to)),
            )
        };
        let n = q().count().await.unwrap();
        let s = z(q().sum(UsageEvent::quantity).await.unwrap());
        out.push(json!({"window": name, "events": n, "quantity": dec(s, 3)}));
    }
    let around: Vec<(Timestamp, Decimal)> = UsageEvent::filter(
        UsageEvent::tenant_id.eq(tid(2))
            & UsageEvent::metric.eq("api_calls")
            & UsageEvent::occurred_at.ge(at("2026-02-28T23:59:59Z"))
            & UsageEvent::occurred_at.lt(at("2026-03-01T00:00:01Z")),
    )
    .order((UsageEvent::occurred_at.asc(), UsageEvent::id.asc()))
    .select((UsageEvent::occurred_at, UsageEvent::quantity))
    .all()
    .await
    .unwrap();
    json!({
        "windows": out,
        "around": around.iter().map(|(t, q)| json!({"occurred_at": ts(*t), "quantity": dec(*q, 3)})).collect::<Vec<_>>(),
    })
}

/// B12 decimal_sums: storage_gb of live tenants grouped by tenant.
async fn b12(_db: &Db) -> Value {
    type Row = (
        String,
        i64,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
    );
    let rows: Vec<Row> = UsageEvent::query()
        .join_on::<Tenant, _, _>(Tenant::id.eq(UsageEvent::tenant_id))
        .filter(UsageEvent::metric.eq("storage_gb") & Tenant::deleted_at.is_null())
        .group(Tenant::slug)
        .select((
            Tenant::slug,
            count(),
            sum(UsageEvent::quantity),
            min(UsageEvent::quantity),
            max(UsageEvent::quantity),
        ))
        .order(Tenant::slug)
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .map(|(slug, n, total, lo, hi)| {
                json!({"tenant": slug, "events": n, "total": dec(z(total), 3),
                       "smallest": dec(z(lo), 3), "largest": dec(z(hi), 3)})
            })
            .collect(),
    )
}

/// B13 invoice_pages: keyset pages of 2 by explicit conditions.
async fn b13(_db: &Db) -> Value {
    let mut pages = Vec::new();
    let newest = Keyset::by((Invoice::issued_at.desc(), Invoice::id.desc()));
    let mut cursor: Option<(Option<Timestamp>, Id<Invoice>)> = None;
    loop {
        let rows =
            Invoice::filter(Invoice::tenant_id.eq(tid(1)) & Invoice::issued_at.is_not_null())
                .keyset(&newest)
                .after(cursor)
                .limit(2)
                .all()
                .await
                .unwrap();
        pages.push(rows.iter().map(|i| i.number.clone()).collect::<Vec<_>>());
        match rows.last() {
            Some(last) => cursor = Some((last.issued_at, last.id)),
            None => break,
        }
    }
    json!(pages)
}

/// B14 cross_tenant_read: everything scoped to tenant 2.
async fn b14(db: &Db) -> Value {
    let t2 = tid(2);
    let lookup = Invoice::filter(Invoice::tenant_id.eq(t2) & Invoice::number.eq("INV-1-2026-02"))
        .first()
        .await
        .unwrap();
    let invoices = Invoice::filter(Invoice::tenant_id.eq(t2))
        .count()
        .await
        .unwrap();
    let item_tenants: Vec<Id<Tenant>> = InvoiceItem::query()
        .join_on::<Invoice, _, _>(
            InvoiceItem::invoice_id.eq(Invoice::id) & InvoiceItem::tenant_id.eq(Invoice::tenant_id),
        )
        .filter(InvoiceItem::tenant_id.eq(t2))
        .select(InvoiceItem::tenant_id)
        .distinct()
        .order(InvoiceItem::tenant_id)
        .all()
        .await
        .unwrap();
    let foreign_items =
        InvoiceItem::filter(InvoiceItem::tenant_id.eq(t2) & InvoiceItem::invoice_id.eq(Id::new(6)))
            .count()
            .await
            .unwrap();
    let events = UsageEvent::filter(UsageEvent::tenant_id.eq(t2))
        .count()
        .await
        .unwrap();
    json!({
        "lookup": lookup.map_or_else(not_found, |i| json!(i.number)),
        "invoices": invoices,
        "item_tenants": item_tenants.iter().map(|t| *t.get()).collect::<Vec<_>>(),
        "foreign_items": foreign_items,
        "balance": money(credit_balance(db, 2).await.unwrap()),
        "events": events,
    })
}

// ---------------------------------------------------------------- writes

/// B15 subscribe_new_tenant: tenant, subscription, prorated invoice in one transaction.
async fn b15(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let tenant = Tenant::new()
                .set(Tenant::slug, "newco".to_string())
                .set(Tenant::name, "NewCo".to_string())
                .create()
                .on(tx)
                .await?;
            let plan = plan_by_code(tx, "starter").await?;
            let sub = Subscription::new()
                .set(Subscription::tenant_id, tenant.id)
                .set(Subscription::plan_id, plan.id)
                .set(Subscription::status, "active".to_string())
                .set(Subscription::seats, 4)
                .set(Subscription::period_start, day("2026-03-15"))
                .set(Subscription::period_end, day("2026-03-31"))
                .create()
                .on(tx)
                .await?;
            let inv = new_invoice(
                tx,
                *tenant.id.get(),
                Some(*sub.id.get()),
                "INV-newco-2026-03",
                "open",
                ("2026-03-15", "2026-03-31"),
                Some(now()),
                Some("2026-03-29"),
            )
            .await?;
            let fee = prorate(plan.price, 17, 31);
            new_item(
                tx,
                &inv,
                "plan",
                "Starter 2026-03-15..2026-03-31",
                dd("1"),
                fee,
                fee,
            )
            .await?;
            finish_invoice(tx, inv).await?;
            Ok::<_, E>(())
        })
        .await;
    if let Err(e) = r {
        return json!({"error": e.label()});
    }
    let tenant = Tenant::filter(Tenant::slug.eq("newco"))
        .sole()
        .await
        .unwrap();
    let sub = Subscription::filter(Subscription::tenant_id.eq(tenant.id))
        .sole()
        .await
        .unwrap();
    let plan = Plan::find(sub.plan_id).await.unwrap();
    let inv = Invoice::filter(Invoice::tenant_id.eq(tenant.id))
        .sole()
        .await
        .unwrap();
    let items = InvoiceItem::filter(
        InvoiceItem::tenant_id.eq(tenant.id) & InvoiceItem::invoice_id.eq(inv.id),
    )
    .order(InvoiceItem::id)
    .all()
    .await
    .unwrap();
    json!({
        "tenant": {"slug": tenant.slug, "status": tenant.status, "lock_version": tenant.lock_version},
        "subscription": {"plan": plan.code, "status": sub.status, "seats": sub.seats,
                         "period_start": sub.period_start.to_string(), "period_end": sub.period_end.to_string()},
        "invoice": {"number": inv.number, "status": inv.status, "subtotal": money(inv.subtotal),
                    "tax": money(inv.tax), "total": money(inv.total),
                    "due_on": inv.due_on.map(|d| d.to_string()), "issued_at": inv.issued_at.map(ts)},
        "items": items.iter().map(item_json).collect::<Vec<_>>(),
    })
}

/// B16 change_plan_upgrade: tenant 1, pro -> scale on 2026-03-15.
async fn b16(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let sub = Subscription::filter(
                Subscription::tenant_id.eq(tid(1)) & Subscription::status.ne("canceled"),
            )
            .sole()
            .on(tx)
            .await?;
            let old = Plan::find(sub.plan_id).on(tx).await?;
            let new = plan_by_code(tx, "scale").await?;
            let sub = sub
                .change()
                .set(Subscription::plan_id, new.id)
                .update()
                .on(tx)
                .await?;
            let inv = new_invoice(
                tx,
                1,
                Some(*sub.id.get()),
                "INV-1-2026-03-P1",
                "open",
                ("2026-03-15", "2026-03-31"),
                Some(now()),
                Some("2026-03-29"),
            )
            .await?;
            let credit_amount = -prorate(old.price, 17, 31);
            let charge = prorate(new.price, 17, 31);
            new_item(
                tx,
                &inv,
                "proration",
                "Credit unused Pro",
                dd("1"),
                credit_amount,
                credit_amount,
            )
            .await?;
            new_item(
                tx,
                &inv,
                "proration",
                "Charge Scale",
                dd("1"),
                charge,
                charge,
            )
            .await?;
            let inv = finish_invoice(tx, inv).await?;
            Ok::<_, E>((sub, new, inv))
        })
        .await;
    let (sub, plan, inv) = match r {
        Ok(v) => v,
        Err(e) => return json!({"error": e.label()}),
    };
    let items = InvoiceItem::filter(
        InvoiceItem::tenant_id.eq(inv.tenant_id) & InvoiceItem::invoice_id.eq(inv.id),
    )
    .order(InvoiceItem::id)
    .all()
    .await
    .unwrap();
    json!({
        "subscription": {"plan": plan.code, "lock_version": sub.lock_version},
        "invoice": {"number": inv.number, "subtotal": money(inv.subtotal), "tax": money(inv.tax),
                    "total": money(inv.total), "status": inv.status},
        "items": items.iter().map(|i| json!({"kind": i.kind, "description": i.description,
                                             "amount": money(i.amount)})).collect::<Vec<_>>(),
    })
}

/// B17 change_plan_downgrade: tenant 2, starter -> free on 2026-03-10, prorated credit.
async fn b17(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let sub = Subscription::filter(
                Subscription::tenant_id.eq(tid(2)) & Subscription::status.ne("canceled"),
            )
            .sole()
            .on(tx)
            .await?;
            let old = Plan::find(sub.plan_id).on(tx).await?;
            let new = plan_by_code(tx, "free").await?;
            let sub = sub
                .change()
                .set(Subscription::plan_id, new.id)
                .update()
                .on(tx)
                .await?;
            let added = prorate(old.price, 22, 31);
            credit(tx, 2, added, "downgrade-proration").await?;
            Ok::<_, E>((sub, new, added))
        })
        .await;
    let (sub, plan, added) = match r {
        Ok(v) => v,
        Err(e) => return json!({"error": e.label()}),
    };
    let created = Invoice::filter(Invoice::tenant_id.eq(tid(2)) & Invoice::created_at.eq(now()))
        .count()
        .await
        .unwrap();
    json!({
        "plan": plan.code, "lock_version": sub.lock_version, "credit_added": money(added),
        "balance": money(credit_balance(db, 2).await.unwrap()), "invoices_created": created,
    })
}

/// B18 pricing_ties: half-away-from-zero line amounts, signed sums in the database.
async fn b18(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let inv = new_invoice(
                tx,
                1,
                None,
                "INV-1-TIES",
                "draft",
                ("2026-03-01", "2026-03-31"),
                None,
                None,
            )
            .await?;
            for (q, u) in [
                ("10.000", "0.0125"),
                ("3.000", "0.0050"),
                ("-10.000", "0.0125"),
                ("7.000", "0.0050"),
                ("1.000", "0.0049"),
                ("2.500", "0.0150"),
            ] {
                let (q, u) = (dd(q), dd(u));
                new_item(tx, &inv, "usage", "Ties", q, u, line(q, u)).await?;
            }
            let inv = finish_invoice(tx, inv).await?;
            Ok::<_, E>(inv)
        })
        .await;
    let inv = match r {
        Ok(v) => v,
        Err(e) => return json!({"error": e.label()}),
    };
    let mine = || {
        InvoiceItem::filter(
            InvoiceItem::tenant_id.eq(inv.tenant_id) & InvoiceItem::invoice_id.eq(inv.id),
        )
    };
    let items = mine().order(InvoiceItem::id).all().await.unwrap();
    let positive = z(mine()
        .filter(InvoiceItem::amount.gt(Decimal::ZERO))
        .sum(InvoiceItem::amount)
        .await
        .unwrap());
    let negative = z(mine()
        .filter(InvoiceItem::amount.lt(Decimal::ZERO))
        .sum(InvoiceItem::amount)
        .await
        .unwrap());
    json!({
        "items": items.iter().map(|i| json!({"quantity": dec(i.quantity, 3),
            "unit_price": dec(i.unit_price, 4), "amount": money(i.amount)})).collect::<Vec<_>>(),
        "positive": money(positive), "negative": money(negative),
        "subtotal": money(inv.subtotal), "tax": money(inv.tax), "total": money(inv.total),
    })
}

async fn usage_event(
    tx: &impl Tx,
    key: Option<&str>,
    quantity: Decimal,
) -> Result<UsageEvent, Error> {
    UsageEvent::new()
        .set(UsageEvent::tenant_id, tid(1))
        .set(UsageEvent::subscription_id, Id::new(1))
        .set(UsageEvent::metric, "api_calls".to_string())
        .set(UsageEvent::quantity, quantity)
        .set(UsageEvent::occurred_at, now())
        .set(UsageEvent::idempotency_key, key.map(str::to_string))
        .create()
        .on(tx)
        .await
}

/// B19 usage_idempotent: each insert in its own savepoint.
async fn b19(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let mut results = Vec::new();
            for (key, q) in [
                ("k-new-1", "10.000"),
                ("k-existing", "5.000"),
                ("k-new-2", "2.500"),
                ("k-new-1", "1.000"),
            ] {
                let r = tx
                    .transaction(async |sp| {
                        usage_event(sp, Some(key), dd(q)).await?;
                        Ok::<_, E>(())
                    })
                    .await;
                results.push(json!({"key": key, "outcome": label_of(r)}));
            }
            Ok::<_, E>(results)
        })
        .await;
    let results = match r {
        Ok(v) => v,
        Err(e) => return json!({"error": e.label()}),
    };
    let mine = || {
        UsageEvent::filter(
            UsageEvent::tenant_id.eq(tid(1)) & UsageEvent::idempotency_key.starts_with("k-"),
        )
    };
    let stored: Vec<(Option<String>, Decimal)> = mine()
        .order(UsageEvent::idempotency_key)
        .select((UsageEvent::idempotency_key, UsageEvent::quantity))
        .all()
        .await
        .unwrap();
    let total = z(mine().sum(UsageEvent::quantity).await.unwrap());
    json!({
        "results": results,
        "stored": stored.iter().map(|(k, q)| json!({"key": k, "quantity": dec(*q, 3)})).collect::<Vec<_>>(),
        "total": dec(total, 3),
    })
}

/// B20 bill_usage: tenant 2, February api_calls against `starter`.
async fn b20(db: &Db) -> Value {
    let (from, to) = feb();
    let r = db
        .transaction_with(imm(), async |tx| {
            let plan = plan_by_code(tx, "starter").await?;
            let used = z(UsageEvent::filter(
                UsageEvent::tenant_id.eq(tid(2))
                    & UsageEvent::metric.eq("api_calls")
                    & UsageEvent::occurred_at.ge(from)
                    & UsageEvent::occurred_at.lt(to),
            )
            .sum(UsageEvent::quantity)
            .on(tx)
            .await?);
            let (used, units, amount) = overage(used, plan.included_units, plan.usage_unit_price);
            let sub = Subscription::filter(
                Subscription::tenant_id.eq(tid(2)) & Subscription::status.ne("canceled"),
            )
            .sole()
            .on(tx)
            .await?;
            let inv = new_invoice(
                tx,
                2,
                Some(*sub.id.get()),
                "INV-2-2026-02-U",
                "open",
                ("2026-02-01", "2026-02-28"),
                Some(now()),
                Some("2026-03-29"),
            )
            .await?;
            if units > Decimal::ZERO {
                let unit = plan.usage_unit_price.unwrap_or(Decimal::ZERO);
                new_item(
                    tx,
                    &inv,
                    "usage",
                    "API calls overage 2026-02",
                    units,
                    unit,
                    amount,
                )
                .await?;
            }
            let inv = finish_invoice(tx, inv).await?;
            Ok::<_, E>((used, units, inv))
        })
        .await;
    let (used, units, inv) = match r {
        Ok(v) => v,
        Err(e) => return json!({"error": e.label()}),
    };
    let items = InvoiceItem::filter(
        InvoiceItem::tenant_id.eq(inv.tenant_id) & InvoiceItem::invoice_id.eq(inv.id),
    )
    .order(InvoiceItem::id)
    .all()
    .await
    .unwrap();
    json!({
        "used": dec(used, 3), "overage_units": dec(units, 3),
        "invoice": {"number": inv.number, "status": inv.status, "subtotal": money(inv.subtotal),
                    "tax": money(inv.tax), "total": money(inv.total)},
        "items": items.iter().map(|i| json!({"description": i.description, "quantity": dec(i.quantity, 3),
            "unit_price": dec(i.unit_price, 4), "amount": money(i.amount)})).collect::<Vec<_>>(),
    })
}

/// Insert a payment, then set `amount_paid` to the database sum of the invoice's payments.
async fn settle(
    tx: &impl Tx,
    inv: Invoice,
    amount: Decimal,
    method: &str,
) -> Result<Invoice, Error> {
    Payment::new()
        .set(Payment::tenant_id, inv.tenant_id)
        .set(Payment::invoice_id, inv.id)
        .set(Payment::amount, amount)
        .set(Payment::method, method.to_string())
        .set(Payment::received_at, now())
        .create()
        .on(tx)
        .await?;
    let paid = round2(z(Payment::filter(
        Payment::tenant_id.eq(inv.tenant_id) & Payment::invoice_id.eq(inv.id),
    )
    .sum(Payment::amount)
    .on(tx)
    .await?));
    let status = if paid == inv.total {
        "paid".to_string()
    } else {
        inv.status.clone()
    };
    inv.change()
        .set(Invoice::amount_paid, paid)
        .set(Invoice::status, status)
        .update()
        .on(tx)
        .await
}

/// B21 payments_partial_full: tenant 3, INV-3-2026-02.
async fn b21(db: &Db) -> Value {
    let mut out = Vec::new();
    for amount in ["20.00", "11.39"] {
        let r = db
            .transaction_with(imm(), async |tx| {
                let inv = invoice_by_number(tx, 3, "INV-3-2026-02").await?;
                let inv = settle(tx, inv, dd(amount), "card").await?;
                let n = Payment::filter(
                    Payment::tenant_id.eq(inv.tenant_id) & Payment::invoice_id.eq(inv.id),
                )
                .count()
                .on(tx)
                .await?;
                Ok::<_, E>((inv, n))
            })
            .await;
        match r {
            Ok((inv, n)) => out.push(
                json!({"status": inv.status, "amount_paid": money(inv.amount_paid),
                "outstanding": money(inv.total - inv.amount_paid), "payments": n}),
            ),
            Err(e) => out.push(json!({"error": e.label()})),
        }
    }
    Value::Array(out)
}

/// B22 check_violations: six failing cases, each its own transaction.
async fn b22(db: &Db) -> Value {
    let mut out = Vec::new();
    let r = db
        .transaction_with(imm(), async |tx| {
            let inv = invoice_by_number(tx, 3, "INV-3-2026-02").await?;
            inv.change()
                .set(Invoice::amount_paid, dd("99999.00"))
                .update()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "overpay", "error": label_of(r)}));
    let r = db
        .transaction_with(imm(), async |tx| {
            let inv = invoice_by_number(tx, 3, "INV-3-2026-02").await?;
            Payment::new()
                .set(Payment::tenant_id, inv.tenant_id)
                .set(Payment::invoice_id, inv.id)
                .set(Payment::amount, dd("0.00"))
                .set(Payment::method, "card".to_string())
                .set(Payment::received_at, now())
                .create()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "zero_payment", "error": label_of(r)}));
    let r = db
        .transaction_with(imm(), async |tx| {
            usage_event(tx, None, dd("-1.000")).await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "negative_usage", "error": label_of(r)}));
    let r = db
        .transaction_with(imm(), async |tx| {
            Subscription::find(Id::new(1))
                .on(tx)
                .await?
                .change()
                .set(Subscription::seats, 0)
                .update()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "zero_seats", "error": label_of(r)}));
    let r = db
        .transaction_with(imm(), async |tx| {
            Plan::find(Id::new(2))
                .on(tx)
                .await?
                .change()
                .set(Plan::price, dd("-1.00"))
                .update()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "negative_price", "error": label_of(r)}));
    let r = db
        .transaction_with(imm(), async |tx| {
            Tenant::find(tid(3))
                .on(tx)
                .await?
                .change()
                .set(Tenant::status, "broken".to_string())
                .update()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "bad_status", "error": label_of(r)}));
    Value::Array(out)
}

/// B23 apply_credits: tenant 1, INV-1-2026-02, twice.
async fn b23(db: &Db) -> Value {
    let mut applied = Vec::new();
    for _ in 0..2 {
        let r = db
            .transaction_with(imm(), async |tx| {
                let inv = invoice_by_number(tx, 1, "INV-1-2026-02").await?;
                let balance = credit_balance(tx, 1).await?;
                let due = inv.total - inv.amount_paid;
                let apply = balance.min(due);
                if apply > Decimal::ZERO {
                    credit(tx, 1, -apply, "applied:INV-1-2026-02").await?;
                    settle(tx, inv, apply, "credit").await?;
                }
                Ok::<_, E>(apply.max(Decimal::ZERO))
            })
            .await;
        applied.push(match r {
            Ok(v) => money(v),
            Err(e) => e.label().to_string(),
        });
    }
    let inv = invoice_by_number(db, 1, "INV-1-2026-02").await.unwrap();
    json!({
        "applied": applied, "balance": money(credit_balance(db, 1).await.unwrap()),
        "amount_paid": money(inv.amount_paid), "outstanding": money(inv.total - inv.amount_paid),
    })
}

/// B24 unique_violations: six cases, each its own transaction.
async fn b24(db: &Db) -> Value {
    async fn sub(db: &Db, status: &str) -> Result<(), E> {
        db.transaction_with(imm(), async |tx| {
            let canceled = if status == "canceled" {
                Some(now())
            } else {
                None
            };
            Subscription::new()
                .set(Subscription::tenant_id, tid(1))
                .set(Subscription::plan_id, Id::new(2))
                .set(Subscription::status, status.to_string())
                .set(Subscription::seats, 1)
                .set(Subscription::period_start, day("2026-03-15"))
                .set(Subscription::period_end, day("2026-03-31"))
                .set(Subscription::canceled_at, canceled)
                .create()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await
    }
    async fn inv(db: &Db, tenant: i64, number: &str) -> Result<(), E> {
        db.transaction_with(imm(), async |tx| {
            new_invoice(
                tx,
                tenant,
                None,
                number,
                "draft",
                ("2026-03-01", "2026-03-31"),
                None,
                None,
            )
            .await?;
            Ok::<_, E>(())
        })
        .await
    }
    async fn slug(db: &Db, slug: &str) -> Result<(), E> {
        db.transaction_with(imm(), async |tx| {
            Tenant::new()
                .set(Tenant::slug, slug.to_string())
                .set(Tenant::name, "Dup".to_string())
                .create()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await
    }
    json!([
        {"case": "second_live_subscription", "result": label_of(sub(db, "active").await)},
        {"case": "second_canceled_subscription", "result": label_of(sub(db, "canceled").await)},
        {"case": "duplicate_number", "result": label_of(inv(db, 1, "INV-1-2026-02").await)},
        {"case": "same_number_other_tenant", "result": label_of(inv(db, 2, "INV-1-2026-02").await)},
        {"case": "duplicate_slug", "result": label_of(slug(db, "acme").await)},
        {"case": "deleted_slug", "result": label_of(slug(db, "umbrella").await)},
    ])
}

/// B25 fk_violations: five cases, each its own transaction.
async fn b25(db: &Db) -> Value {
    let mut out = Vec::new();
    let r = db
        .transaction_with(imm(), async |tx| {
            Payment::new()
                .set(Payment::tenant_id, tid(1))
                .set(Payment::invoice_id, Id::new(99999))
                .set(Payment::amount, dd("1.00"))
                .set(Payment::method, "card".to_string())
                .set(Payment::received_at, now())
                .create()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "payment_missing_invoice", "error": label_of(r)}));
    let r = db
        .transaction_with(imm(), async |tx| {
            Subscription::new()
                .set(Subscription::tenant_id, tid(1))
                .set(Subscription::plan_id, Id::new(999))
                .set(Subscription::status, "canceled".to_string())
                .set(Subscription::seats, 1)
                .set(Subscription::period_start, day("2026-03-15"))
                .set(Subscription::period_end, day("2026-03-31"))
                .set(Subscription::canceled_at, Some(now()))
                .create()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "subscription_missing_plan", "error": label_of(r)}));
    let r = db
        .transaction_with(imm(), async |tx| {
            Plan::find(Id::new(3))
                .on(tx)
                .await?
                .destroy()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "delete_plan_in_use", "error": label_of(r)}));
    let r = db
        .transaction_with(imm(), async |tx| {
            Tenant::find(tid(1))
                .on(tx)
                .await?
                .force_destroy()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "delete_tenant_in_use", "error": label_of(r)}));
    let r = db
        .transaction_with(imm(), async |tx| {
            InvoiceItem::new()
                .set(InvoiceItem::tenant_id, tid(2))
                .set(InvoiceItem::invoice_id, Id::new(6))
                .set(InvoiceItem::kind, "adjustment".to_string())
                .set(InvoiceItem::description, "foreign".to_string())
                .set(InvoiceItem::quantity, dd("1.000"))
                .set(InvoiceItem::unit_price, dd("1.0000"))
                .set(InvoiceItem::amount, dd("1.00"))
                .create()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    out.push(json!({"case": "item_foreign_invoice", "error": label_of(r)}));
    Value::Array(out)
}

/// B26 optimistic_lock: tenant 2 loaded twice.
async fn b26(_db: &Db) -> Value {
    let a = Tenant::find(tid(2)).await.unwrap();
    let b = Tenant::find(tid(2)).await.unwrap();
    let first = outcome(
        a.change()
            .set(Tenant::name, "Globex Inc".to_string())
            .update()
            .await,
    );
    let second = outcome(
        b.change()
            .set(Tenant::status, "suspended".to_string())
            .update()
            .await,
    );
    let fresh = Tenant::find(tid(2)).await.unwrap();
    let retry = outcome(
        fresh
            .change()
            .set(Tenant::status, "suspended".to_string())
            .update()
            .await,
    );
    let row = Tenant::find(tid(2)).await.unwrap();
    json!({"first": first, "second": second, "retry": retry, "name": row.name,
           "status": row.status, "lock_version": row.lock_version})
}

async fn live_slugs(_db: &impl Executor) -> Vec<String> {
    Tenant::query()
        .order(Tenant::slug)
        .select(Tenant::slug)
        .all()
        .await
        .unwrap()
}

/// B27 soft_delete_tenant: tenant 5, with bulk updates of its children.
async fn b27(db: &Db) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            Tenant::find(tid(5)).on(tx).await?.destroy().on(tx).await?;
            let canceled = Subscription::filter(
                Subscription::tenant_id.eq(tid(5)) & Subscription::status.ne("canceled"),
            )
            .change()
            .set(Subscription::status, "canceled".to_string())
            .set(Subscription::canceled_at, Some(now()))
            .touch()
            .update_all()
            .on(tx)
            .await?;
            let voided = Invoice::filter(
                Invoice::tenant_id.eq(tid(5)) & Invoice::status.in_list(vec!["draft", "open"]),
            )
            .change()
            .set(Invoice::status, "void".to_string())
            .update_all()
            .on(tx)
            .await?;
            Ok::<_, E>((canceled, voided))
        })
        .await;
    let (canceled, voided) = match r {
        Ok(v) => v,
        Err(e) => return json!({"error": e.label()}),
    };
    let lookup = Tenant::filter(Tenant::slug.eq("hooli"))
        .first()
        .await
        .unwrap();
    let row = Tenant::query()
        .with_deleted()
        .filter(Tenant::id.eq(tid(5)))
        .sole()
        .await
        .unwrap();
    let t5 = tid(5);
    let invoices = Invoice::filter(Invoice::tenant_id.eq(t5))
        .count()
        .await
        .unwrap();
    let items = InvoiceItem::filter(InvoiceItem::tenant_id.eq(t5))
        .count()
        .await
        .unwrap();
    let events = UsageEvent::filter(UsageEvent::tenant_id.eq(t5))
        .count()
        .await
        .unwrap();
    json!({
        "live": live_slugs(db).await,
        "lookup": lookup.map_or_else(not_found, |t| json!(t.slug)),
        "deleted_at": row.deleted_at.map(ts), "lock_version": row.lock_version,
        "canceled": canceled, "voided": voided,
        "children": {"invoices": invoices, "items": items, "usage_events": events},
        "mrr": money(total_mrr(db).await),
    })
}

/// B28 restore_and_slug: tenant 4 (`umbrella`).
async fn b28(db: &Db) -> Value {
    let create = db
        .transaction_with(imm(), async |tx| {
            Tenant::new()
                .set(Tenant::slug, "umbrella".to_string())
                .set(Tenant::name, "Umbrella 2".to_string())
                .create()
                .on(tx)
                .await?;
            Ok::<_, E>(())
        })
        .await;
    let t = Tenant::query()
        .with_deleted()
        .filter(Tenant::id.eq(tid(4)))
        .sole()
        .await
        .unwrap();
    t.change()
        .set(Tenant::deleted_at, None)
        .update()
        .await
        .unwrap();
    let live_after_restore = live_slugs(db).await.iter().any(|s| s == "umbrella");
    let t = Tenant::find(tid(4)).await.unwrap();
    let lock_after_restore = t.lock_version;
    t.destroy().await.unwrap();
    let row = Tenant::query()
        .with_deleted()
        .filter(Tenant::id.eq(tid(4)))
        .sole()
        .await
        .unwrap();
    json!({
        "create_live_slug": label_of(create), "live_after_restore": live_after_restore,
        "lock_after_restore": lock_after_restore, "deleted_after": row.deleted_at.map(ts),
        "lock_after_delete": row.lock_version,
    })
}

/// B29 cross_tenant_write_guard: acting as tenant 2 against tenant 1's invoice.
async fn b29(db: &Db) -> Value {
    let target = Invoice::filter(Invoice::number.eq("INV-1-2026-02"))
        .order(Invoice::id)
        .first()
        .await
        .unwrap()
        .expect("invoice")
        .id;
    let r = db
        .transaction_with(imm(), async |tx| {
            let updated = Invoice::filter(Invoice::tenant_id.eq(tid(2)) & Invoice::id.eq(target))
                .change()
                .set(Invoice::status, "void".to_string())
                .update_all()
                .on(tx)
                .await?;
            let deleted = InvoiceItem::filter(
                InvoiceItem::tenant_id.eq(tid(2)) & InvoiceItem::invoice_id.eq(target),
            )
            .delete_all()
            .on(tx)
            .await?;
            credit(tx, 2, dd("5.00"), "own").await?;
            Ok::<_, E>((updated, deleted))
        })
        .await;
    let (updated, deleted) = match r {
        Ok(v) => v,
        Err(e) => return json!({"error": e.label()}),
    };
    let t1_status: Option<String> =
        Invoice::filter(Invoice::tenant_id.eq(tid(1)) & Invoice::id.eq(target))
            .select(Invoice::status)
            .first()
            .await
            .unwrap();
    let t1_items =
        InvoiceItem::filter(InvoiceItem::tenant_id.eq(tid(1)) & InvoiceItem::invoice_id.eq(target))
            .count()
            .await
            .unwrap();
    json!({
        "updated": updated, "deleted": deleted, "t1_status": t1_status, "t1_items": t1_items,
        "t1_balance": money(credit_balance(db, 1).await.unwrap()),
        "t2_balance": money(credit_balance(db, 2).await.unwrap()),
    })
}

/// B30 savepoints: tenant 3.
async fn b30(db: &Db) -> Value {
    let one = db
        .transaction_with(imm(), async |tx| {
            credit(tx, 3, dd("7.00"), "sp-a").await?;
            let inner = tx
                .transaction(async |sp| {
                    credit(sp, 3, dd("8.00"), "sp-b").await?;
                    let inv = invoice_by_number(sp, 3, "INV-3-2026-02").await?;
                    Payment::new()
                        .set(Payment::tenant_id, inv.tenant_id)
                        .set(Payment::invoice_id, inv.id)
                        .set(Payment::amount, dd("0.00"))
                        .set(Payment::method, "card".to_string())
                        .set(Payment::received_at, now())
                        .create()
                        .await?;
                    Ok::<_, E>(())
                })
                .await;
            credit(tx, 3, dd("9.00"), "sp-c").await?;
            Ok::<_, E>(label_of(inner))
        })
        .await;
    let inner = match one {
        Ok(l) => l,
        Err(e) => e.label().to_string(),
    };
    let two = db
        .transaction_with(imm(), async |tx| {
            credit(tx, 3, dd("4.00"), "sp-d").await?;
            Err::<(), E>(E::Abort("conflict"))
        })
        .await;
    let outer = label_of(two);
    let reasons: Vec<String> =
        Credit::filter(Credit::tenant_id.eq(tid(3)) & Credit::reason.starts_with("sp-"))
            .order(Credit::reason)
            .select(Credit::reason)
            .all()
            .await
            .unwrap();
    json!({"inner": inner, "outer": outer, "reasons": reasons,
           "balance": money(credit_balance(db, 3).await.unwrap())})
}

/// B31 bulk_seats: one bulk update with an expression.
async fn b31(_db: &Db) -> Value {
    let affected = Subscription::filter(
        Subscription::tenant_id.in_list(vec![tid(1), tid(2)]) & Subscription::status.eq("active"),
    )
    .change()
    .set(Subscription::seats, Subscription::seats + 2)
    .update_all()
    .await
    .unwrap();
    let rows = Subscription::filter(
        Subscription::tenant_id.in_list(vec![tid(1), tid(2)]) & Subscription::status.ne("canceled"),
    )
    .order(Subscription::tenant_id)
    .all()
    .await
    .unwrap();
    json!({"affected": affected, "rows": rows.iter().map(|s| json!({
        "tenant": s.tenant_id.get(), "seats": s.seats, "lock_version": s.lock_version,
        "updated_at": ts(s.updated_at)})).collect::<Vec<_>>()})
}
