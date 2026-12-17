//! Workload steps. Each returns the JSON `value` the SPEC defines.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::AtomicBool;

use loco_orm::exec::Primary;
use loco_orm::expr::{avg_decimal, count, max, min, round, round_mode, row_number, sum, Window};
use loco_orm::prelude::*;
use loco_orm::sql::RoundMode;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::schema::{Capture, Currency, FxRate, Latest, Payment};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

/// True when the run is against PostgreSQL (kept for the harness; no step differs).
pub static PG: AtomicBool = AtomicBool::new(false);

pub const ALL: &[(&str, Step)] = &[
    ("P01", |db| Box::pin(p01(db))),
    ("P02", |db| Box::pin(p02(db))),
    ("P03", |db| Box::pin(p03(db))),
    ("P04", |db| Box::pin(p04(db))),
    ("P05", |db| Box::pin(p05(db))),
    ("P06", |db| Box::pin(p06(db))),
    ("P07", |db| Box::pin(p07(db))),
    ("P08", |db| Box::pin(p08(db))),
    ("P09", |db| Box::pin(p09(db))),
    ("P10", |db| Box::pin(p10(db))),
    ("P11", |db| Box::pin(p11(db))),
    ("P12", |db| Box::pin(p12(db))),
];

fn now() -> Timestamp {
    chrono::DateTime::from_timestamp(crate::r#gen::NOW_SECS, 0).unwrap()
}

fn day(s: &str) -> Date {
    s.parse().unwrap()
}

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

/// Exact decimal string at `scale`, half away from zero (CONVENTIONS section 2).
fn dec(x: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        x.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn odec(x: Option<Decimal>, scale: u32) -> Value {
    x.map_or(Value::Null, |v| json!(dec(v, scale)))
}

/// `payments x fx_rates` on the currency and one rate date.
macro_rules! priced {
    ($date:expr) => {
        Payment::query().join_on::<FxRate, _, _>(
            FxRate::currency.eq(Payment::currency) & FxRate::as_of.eq(day($date)),
        )
    };
}

/// A payment's USD value at the rate (unrounded).
macro_rules! usd {
    () => {
        Payment::amount * FxRate::usd_per_unit
    };
}

/// P01 per currency: count, sum, min, max, avg.
async fn p01(db: &Db) -> Value {
    type Row = (
        String,
        i64,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
        Option<Decimal>,
    );
    let rows: Vec<Row> = Payment::query()
        .group(Payment::currency)
        .select((
            Payment::currency,
            count(),
            sum(Payment::amount),
            min(Payment::amount),
            max(Payment::amount),
            avg_decimal(Payment::amount),
        ))
        .order(Payment::currency)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([
            r.0,
            r.1,
            odec(r.2, 4),
            odec(r.3, 4),
            odec(r.4, 4),
            odec(r.5, 4)
        ]))
        .collect::<Vec<_>>())
}

/// The newest rate on or before `date` for every currency: `row_number() = 1` in a derived table.
async fn latest(db: &Db, date: &str) -> Vec<Latest> {
    Query::<Latest>::derived(
        FxRate::filter(FxRate::as_of.le(day(date))).select((
            FxRate::currency.as_(Latest::currency),
            FxRate::usd_per_unit.as_(Latest::usd_per_unit),
            row_number()
                .over(
                    Window::new()
                        .partition_by(FxRate::currency)
                        .order(FxRate::as_of.desc()),
                )
                .as_(Latest::rn),
        )),
    )
    .filter(Latest::rn.eq(1))
    .order(Latest::currency)
    .all(db)
    .await
    .unwrap()
}

/// P02 the rate that applies on a weekend (the newest one on or before the day) and on a day
/// before any rate exists.
async fn p02(db: &Db) -> Value {
    let mut out = serde_json::Map::new();
    for date in ["2026-02-26", "2026-02-28", "2026-03-01", "2026-02-25"] {
        let rows = latest(db, date).await;
        out.insert(
            date.to_string(),
            json!(rows
                .iter()
                .map(|r| json!([r.currency, dec(r.usd_per_unit, 8)]))
                .collect::<Vec<_>>()),
        );
    }
    Value::Object(out)
}

/// P03 each payment converted at the 02-27 rate: the exact product, then rounded to cents three
/// ways in SQL (half away, half even, floor).
async fn p03(db: &Db) -> Value {
    let rows: Vec<(String, Decimal, Decimal, Decimal, Decimal)> = priced!("2026-02-27")
        .select((
            Payment::reference,
            usd!(),
            round(usd!(), 2),
            round_mode(usd!(), 2, RoundMode::HalfEven),
            round_mode(usd!(), 2, RoundMode::Floor),
        ))
        .order(Payment::reference)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([r.0, dec(r.1, 8), dec(r.2, 2), dec(r.3, 2), dec(r.4, 2)]))
        .collect::<Vec<_>>())
}

/// P04 every payment rounded one digit short of its currency's exponent (JPY 0, KWD 2, the rest
/// 1, so the .x5 amounts are ties): half away vs half even vs toward zero.
async fn p04(db: &Db) -> Value {
    let mut out = Vec::new();
    for c in Currency::query()
        .order(Currency::code)
        .all(db)
        .await
        .unwrap()
    {
        let digits = (c.exponent - 1).max(0);
        let rows: Vec<(String, Decimal, Decimal, Decimal)> =
            Payment::filter(Payment::currency.eq(c.code.clone()))
                .select((
                    Payment::reference,
                    round(Payment::amount, digits),
                    round_mode(Payment::amount, digits, RoundMode::HalfEven),
                    round_mode(Payment::amount, digits, RoundMode::TowardZero),
                ))
                .order(Payment::reference)
                .all(db)
                .await
                .unwrap();
        let scale = u32::try_from(digits).unwrap();
        out.push(json!([
            c.code,
            rows.iter()
                .map(|r| json!([r.0, dec(r.1, scale), dec(r.2, scale), dec(r.3, scale)]))
                .collect::<Vec<_>>()
        ]));
    }
    json!(out)
}

/// P05 rounding drift: the sum of rounded lines against the rounded sum, in cents.
async fn p05(db: &Db) -> Value {
    let (lines, whole, even): (Option<Decimal>, Option<Decimal>, Option<Decimal>) =
        priced!("2026-02-27")
            .select((
                sum(round(usd!(), 2)),
                round(sum(usd!()), 2),
                sum(round_mode(usd!(), 2, RoundMode::HalfEven)),
            ))
            .first(db)
            .await
            .unwrap()
            .unwrap();
    let drift = lines.zip(whole).map(|(a, b)| a - b);
    json!({"sum_of_rounded": odec(lines, 2), "rounded_sum": odec(whole, 2),
           "sum_of_half_even": odec(even, 2), "drift": odec(drift, 2)})
}

async fn payment(db: &Db, reference: &str) -> Payment {
    Payment::query()
        .filter(Payment::reference.eq(reference))
        .first(db)
        .await
        .unwrap()
        .unwrap()
}

/// Rebuild `payments.captured` from the captures; a CHECK on the payment refuses an over-capture.
async fn settle<E: Primary>(e: &E, id: Id<Payment>) -> Result<Decimal> {
    let total: Option<Decimal> = Capture::filter(Capture::payment_id.eq(id))
        .select(sum(Capture::amount))
        .first(e)
        .await?
        .flatten();
    let total = total.unwrap_or(Decimal::ZERO);
    Payment::filter(Payment::id.eq(id))
        .change()
        .set(Payment::captured, total)
        .update_all(e)
        .await?;
    Ok(total)
}

/// Capture `amount` once per idempotency key: a replay returns the first capture unchanged.
async fn capture(db: &Db, reference: &str, key: &str, amount: Decimal) -> (Capture, bool) {
    let p = payment(db, reference).await;
    // Look first (a failed INSERT burns a PostgreSQL sequence value); the unique index still
    // settles a race, and its violation is answered with the winner's row.
    if let Some(c) = Capture::query()
        .filter(Capture::idem_key.eq(key))
        .first(db)
        .await
        .unwrap()
    {
        return (c, false);
    }
    let made = Capture::new()
        .set(Capture::payment_id, p.id)
        .set(Capture::idem_key, key)
        .set(Capture::amount, amount)
        .set(Capture::created_at, now())
        .create(db)
        .await;
    match made {
        Ok(c) => {
            settle(db, p.id).await.unwrap();
            (c, true)
        }
        Err(e) if e.label() == "unique_violation" => {
            let c = Capture::query()
                .filter(Capture::idem_key.eq(key))
                .first(db)
                .await
                .unwrap()
                .unwrap();
            (c, false)
        }
        Err(e) => panic!("capture: {e}"),
    }
}

/// P06 idempotent capture: the replay returns the same row and captures nothing twice.
async fn p06(db: &Db) -> Value {
    let (a, first) = capture(db, "p-001", "k-001", d("40.00")).await;
    let (b, replay) = capture(db, "p-001", "k-001", d("40.00")).await;
    let (_, second) = capture(db, "p-001", "k-002", d("35.50")).await;
    let (c, retried) = capture(db, "p-001", "k-002", d("99.00")).await;
    let p = payment(db, "p-001").await;
    json!({"first_created": first, "replay_created": replay, "second_created": second,
           "retry_created": retried, "same_row": a.id == b.id, "retry_amount": dec(c.amount, 4),
           "captured": dec(p.captured, 4), "captures": Capture::filter(Capture::payment_id.eq(p.id)).count(db).await.unwrap()})
}

/// P07 an over-capture is refused and rolled back whole (the capture row does not survive).
async fn p07(db: &Db) -> Value {
    let p = payment(db, "p-001").await;
    let attempt: Result<Decimal> = db
        .transaction(async |tx| {
            Capture::new()
                .set(Capture::payment_id, p.id)
                .set(Capture::idem_key, "k-over")
                .set(Capture::amount, d("100.00"))
                .set(Capture::created_at, now())
                .create(tx)
                .await?;
            settle(tx, p.id).await
        })
        .await;
    let p = payment(db, "p-001").await;
    json!({"error": attempt.err().map(|e| e.label().to_string()),
           "captured": dec(p.captured, 4),
           "captures": Capture::filter(Capture::payment_id.eq(p.id)).count(db).await.unwrap(),
           "over_key": Capture::filter(Capture::idem_key.eq("k-over")).count(db).await.unwrap()})
}

/// P08 split 45.50 into three cent-exact captures: the floor share each, the remainder to the first.
async fn p08(db: &Db) -> Value {
    let p = payment(db, "p-012").await;
    let cents = (p.amount * d("100")).trunc();
    let share = (cents / d("3")).floor();
    let rest = cents - share * d("3");
    let mut parts = Vec::new();
    for i in 0..3 {
        let c = if i == 0 { share + rest } else { share };
        let amount = c / d("100");
        let (row, _) = capture(db, "p-012", &format!("split-{i}"), amount).await;
        parts.push(dec(row.amount, 4));
    }
    let p = payment(db, "p-012").await;
    json!({"parts": parts, "captured": dec(p.captured, 4), "whole": dec(p.amount, 4),
           "exact": p.captured == p.amount})
}

/// P09 status transitions in bulk: part-captured payments are `partial`, a full one `captured`.
async fn p09(db: &Db) -> Value {
    Payment::filter(Payment::captured.gt(Decimal::ZERO) & Payment::captured.lt(Payment::amount))
        .change()
        .set(Payment::status, "partial")
        .update_all(db)
        .await
        .unwrap();
    Payment::filter(Payment::captured.eq(Payment::amount))
        .change()
        .set(Payment::status, "captured")
        .update_all(db)
        .await
        .unwrap();
    let voided =
        Payment::filter(Payment::reference.eq("p-009") & Payment::captured.eq(Decimal::ZERO))
            .change()
            .set(Payment::status, "void")
            .update_all(db)
            .await
            .unwrap();
    let rows: Vec<(String, i64)> = Payment::query()
        .group(Payment::status)
        .select((Payment::status, count()))
        .order(Payment::status)
        .all(db)
        .await
        .unwrap();
    json!({"voided": voided, "by_status": rows.iter().map(|r| json!([r.0, r.1])).collect::<Vec<_>>()})
}

/// P10 running captured total per payment, in capture order.
async fn p10(db: &Db) -> Value {
    type Row = (Id<Payment>, Id<Capture>, Decimal, Option<Decimal>);
    let rows: Vec<Row> = Capture::query()
        .select((
            Capture::payment_id,
            Capture::id,
            Capture::amount,
            sum(Capture::amount).over(
                Window::new()
                    .partition_by(Capture::payment_id)
                    .order(Capture::id),
            ),
        ))
        .order(Capture::id)
        .all(db)
        .await
        .unwrap();
    json!(rows
        .iter()
        .map(|r| json!([
            r.0.get().to_owned(),
            r.1.get().to_owned(),
            dec(r.2, 4),
            odec(r.3, 4)
        ]))
        .collect::<Vec<_>>())
}

/// P11 a payment in a currency with no rate converts to NULL, never to zero (a LEFT JOIN).
async fn p11(db: &Db) -> Value {
    Currency::new()
        .set(Currency::code, "CHF")
        .set(Currency::exponent, 2)
        .create(db)
        .await
        .unwrap();
    Payment::new()
        .set(Payment::reference, "p-013")
        .set(Payment::merchant, "acme")
        .set(Payment::currency, "CHF")
        .set(Payment::amount, d("10.0000"))
        .set(Payment::captured, Decimal::ZERO)
        .set(Payment::status, "authorized")
        .set(Payment::placed_on, day("2026-02-27"))
        .create(db)
        .await
        .unwrap();
    let rows: Vec<(String, Option<Decimal>)> = Payment::query()
        .left_join_on::<FxRate, _, _>(
            FxRate::currency.eq(Payment::currency) & FxRate::as_of.eq(day("2026-02-27")),
        )
        .filter(Payment::reference.in_list(["p-001", "p-013", "p-005"]))
        .select((Payment::reference, usd!()))
        .order(Payment::reference)
        .all(db)
        .await
        .unwrap();
    let unpriced = Payment::query()
        .left_join_on::<FxRate, _, _>(
            FxRate::currency.eq(Payment::currency) & FxRate::as_of.eq(day("2026-02-27")),
        )
        .filter(FxRate::id.is_null())
        .count(db)
        .await
        .unwrap();
    json!({"rows": rows.iter().map(|r| json!([r.0, odec(r.1, 8)])).collect::<Vec<_>>(),
           "unpriced": unpriced})
}

/// P12 the database's own refusals, by label.
async fn p12(db: &Db) -> Value {
    let p = payment(db, "p-002").await;
    let fk = Capture::new()
        .set(Capture::payment_id, Id::new(9999))
        .set(Capture::idem_key, "fk")
        .set(Capture::amount, d("1"))
        .set(Capture::created_at, now())
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let zero = Capture::new()
        .set(Capture::payment_id, p.id)
        .set(Capture::idem_key, "zero")
        .set(Capture::amount, d("0"))
        .set(Capture::created_at, now())
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let rate = FxRate::new()
        .set(FxRate::currency, "EUR")
        .set(FxRate::as_of, day("2026-02-27"))
        .set(FxRate::usd_per_unit, d("1.5"))
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let negative = FxRate::new()
        .set(FxRate::currency, "EUR")
        .set(FxRate::as_of, day("2026-03-02"))
        .set(FxRate::usd_per_unit, d("-1"))
        .create(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    let over = Payment::filter(Payment::id.eq(p.id))
        .change()
        .set(Payment::captured, d("1000"))
        .update_all(db)
        .await
        .err()
        .map(|e| e.label().to_string());
    json!({"foreign_key": fk, "zero_capture": zero, "duplicate_rate": rate,
           "negative_rate": negative, "captured_over_amount": over})
}
