//! Workload steps of the payroll app. Each returns the JSON `value` the SPEC defines
//! (decimals as exact strings, half away from zero).

use std::future::Future;
use std::pin::Pin;

use chrono::NaiveDate;
use loco_orm::expr::{count_of, dense_rank, lag, max, rank, sum, Window};
use loco_orm::prelude::*;
use loco_orm::sql::{add_days, round, select, val};
use rust_decimal::{Decimal, RoundingStrategy};
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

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
    ("P13", |db| Box::pin(p13(db))),
    ("P14", |db| Box::pin(p14(db))),
    ("P15", |db| Box::pin(p15(db))),
];

pub fn now() -> Timestamp {
    "2026-03-01T12:00:00Z".parse().unwrap()
}

fn day(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn r2(x: Decimal) -> Decimal {
    x.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// Exact decimal string at `scale`, half away from zero (CONVENTIONS section 2).
fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn err(e: &loco_orm::Error) -> Value {
    json!({ "error": e.label() })
}

fn imm() -> TxOptions {
    TxOptions::new().immediate()
}

struct Calc {
    hours: Decimal,
    gross: Decimal,
    deducted: Decimal,
    net: Decimal,
}

/// One employee's pay for one period: approved hours (8h a day regular, the rest at 1.5),
/// retro hours applied in this period at the plain rate, then the deductions (flat as is,
/// percentages of gross rounded to cents). `None` when there is nothing to pay.
async fn compute(
    ex: &impl Executor,
    e: &Employee,
    period: i64,
) -> Result<Option<Calc>, loco_orm::Error> {
    let hs: Vec<Decimal> = Timesheet::filter(
        Timesheet::employee_id.eq(*e.id.get())
            & Timesheet::period_id.eq(period)
            & Timesheet::approved.eq(true),
    )
    .select(Timesheet::hours)
    .order(Timesheet::worked_on)
    .all()
    .on(ex)
    .await?;
    let retro: Vec<Decimal> = Adjustment::filter(
        Adjustment::employee_id.eq(*e.id.get()) & Adjustment::apply_period_id.eq(period),
    )
    .select(Adjustment::hours_delta)
    .all()
    .on(ex)
    .await?;
    if hs.is_empty() && retro.is_empty() {
        return Ok(None);
    }
    let deds: Vec<(String, Decimal)> = Deduction::filter(Deduction::employee_id.eq(*e.id.get()))
        .select((Deduction::kind, Deduction::amount))
        .order(Deduction::code)
        .all()
        .on(ex)
        .await?;
    let eight = Decimal::from(8);
    let (mut reg, mut ot) = (Decimal::ZERO, Decimal::ZERO);
    for h in &hs {
        reg += (*h).min(eight);
        ot += (*h - eight).max(Decimal::ZERO);
    }
    let retro: Decimal = retro.iter().sum();
    let rate = e.hourly_rate;
    let gross = r2(reg * rate + ot * rate * Decimal::new(15, 1) + retro * rate);
    let deducted: Decimal = deds
        .iter()
        .map(|(k, a)| {
            if k == "flat" {
                r2(*a)
            } else {
                r2(gross * *a / Decimal::from(100))
            }
        })
        .sum();
    Ok(Some(Calc {
        hours: reg + ot + retro,
        gross,
        deducted,
        net: gross - deducted,
    }))
}

type Closed = Result<(i64, Decimal, Decimal), &'static str>;

/// Close a pay period: lock its row, refuse a second close, pay every active employee, mark it closed.
async fn close_period(db: &Db, pid: i64) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let Some(p) = PayPeriod::filter(PayPeriod::id.eq(Id::new(pid)))
                .lock()
                .first()
                .on(tx)
                .await?
            else {
                return Ok::<_, loco_orm::Error>(Err("period_missing"));
            };
            if p.status == "closed" {
                return Ok(Err("already_closed"));
            }
            let (mut n, mut gross, mut net) = (0i64, Decimal::ZERO, Decimal::ZERO);
            for e in Employee::filter(Employee::active.eq(true))
                .order(Employee::id)
                .all()
                .on(tx)
                .await?
            {
                let Some(c) = compute(tx, &e, pid).await? else {
                    continue;
                };
                Payslip::new()
                    .set(Payslip::employee_id, *e.id.get())
                    .set(Payslip::period_id, pid)
                    .set(Payslip::gross, c.gross)
                    .set(Payslip::deducted, c.deducted)
                    .set(Payslip::net, c.net)
                    .set(Payslip::created_at, now())
                    .create()
                    .on(tx)
                    .await?;
                n += 1;
                gross += c.gross;
                net += c.net;
            }
            p.change()
                .set(PayPeriod::status, "closed".to_string())
                .set(PayPeriod::closed_at, Some(now()))
                .update()
                .on(tx)
                .await?;
            Ok(Ok((n, gross, net)))
        })
        .await;
    closed_json(r)
}

fn closed_json(r: Result<Closed, loco_orm::Error>) -> Value {
    match r {
        Ok(Ok((n, g, net))) => json!({"payslips": n, "gross": dec(g, 2), "net": dec(net, 2)}),
        Ok(Err(label)) => json!({"error": label}),
        Err(e) => err(&e),
    }
}

/// P01 roster: head count per department, and the inactive employees.
async fn p01(_db: &Db) -> Value {
    let by_dept: Vec<(String, i64)> = Employee::query()
        .order(Employee::dept)
        .group(Employee::dept)
        .select((Employee::dept, count_of(Employee::id)))
        .all()
        .await
        .unwrap();
    let inactive: Vec<String> = Employee::filter(Employee::active.eq(false))
        .select(Employee::code)
        .order(Employee::code)
        .all()
        .await
        .unwrap();
    json!({
        "by_dept": by_dept.iter().map(|(d, n)| json!({"dept": d, "n": n})).collect::<Vec<_>>(),
        "inactive": inactive,
    })
}

/// P02 pay preview of the open period 3 for the first eight employees.
async fn p02(db: &Db) -> Value {
    let emps = Employee::filter(Employee::id.le(Id::new(8)))
        .order(Employee::id)
        .all()
        .await
        .unwrap();
    let mut out = vec![];
    for e in emps {
        let c = compute(db, &e, 3).await.unwrap().unwrap();
        out.push(json!({
            "code": e.code, "hours": dec(c.hours, 2), "gross": dec(c.gross, 2),
            "deducted": dec(c.deducted, 2), "net": dec(c.net, 2),
        }));
    }
    Value::Array(out)
}

/// P03 rounding in SQL: a 15% raise rounded to cents (half away from zero) per employee,
/// and the department mean rate rounded to cents.
async fn p03(_db: &Db) -> Value {
    let raise: Vec<(String, Decimal)> = Employee::filter(Employee::id.le(Id::new(8)))
        .select((
            Employee::code,
            round(Employee::hourly_rate * Decimal::new(115, 2), 2),
        ))
        .order(Employee::id)
        .all()
        .await
        .unwrap();
    let total: Option<Decimal> = Employee::query()
        .select(sum(Employee::hourly_rate))
        .first()
        .await
        .unwrap()
        .flatten();
    json!({
        "raise": raise.iter().map(|(c, r)| json!({"code": c, "rate": dec(*r, 2)})).collect::<Vec<_>>(),
        "rate_sum": dec(total.unwrap_or_default(), 2),
    })
}

/// P04 close period 3 (retro adjustments included), then close it again.
async fn p04(db: &Db) -> Value {
    let first = close_period(db, 3).await;
    let again = close_period(db, 3).await;
    let p = PayPeriod::find(Id::new(3)).await.unwrap();
    let retro: Vec<(i64, Decimal)> =
        Payslip::filter(Payslip::period_id.eq(3) & Payslip::employee_id.in_list([2_i64, 3, 5]))
            .select((Payslip::employee_id, Payslip::gross))
            .order(Payslip::employee_id)
            .all()
            .await
            .unwrap();
    json!({
        "first": first, "again": again, "status": p.status, "closed": p.closed_at.is_some(),
        "retro": retro.iter().map(|(e, g)| json!({"employee": e, "gross": dec(*g, 2)})).collect::<Vec<_>>(),
    })
}

/// P05 four closers race for period 4: exactly one pays, the rest see it closed.
async fn p05(db: &Db) -> Value {
    let (a, b, c, d) = tokio::join!(
        close_period(db, 4),
        close_period(db, 4),
        close_period(db, 4),
        close_period(db, 4)
    );
    let all = [a, b, c, d];
    let winners: Vec<&Value> = all.iter().filter(|v| v.get("error").is_none()).collect();
    let mut losers: Vec<String> = all
        .iter()
        .filter_map(|v| v.get("error").and_then(|e| e.as_str()).map(String::from))
        .collect();
    losers.sort();
    let slips = Payslip::filter(Payslip::period_id.eq(4))
        .count()
        .await
        .unwrap();
    json!({"winners": winners.len(), "losers": losers, "payslips": slips, "result": winners.first()})
}

/// Record hours on a day, refused (application rule) once the period is closed.
async fn add_timesheet(db: &Db, emp: i64, period: i64, worked_on: &str, hours: Decimal) -> Value {
    let r = db
        .transaction_with(imm(), async |tx| {
            let Some(p) = PayPeriod::filter(PayPeriod::id.eq(Id::new(period)))
                .lock()
                .first()
                .on(tx)
                .await?
            else {
                return Ok::<_, loco_orm::Error>(Err("period_missing"));
            };
            if p.status == "closed" {
                return Ok(Err("period_closed"));
            }
            let t = Timesheet::new()
                .set(Timesheet::employee_id, emp)
                .set(Timesheet::period_id, period)
                .set(Timesheet::worked_on, day(worked_on))
                .set(Timesheet::hours, hours)
                .set(Timesheet::approved, true)
                .create()
                .on(tx)
                .await?;
            Ok(Ok(*t.id.get()))
        })
        .await;
    match r {
        Ok(Ok(_)) => json!("created"),
        Ok(Err(l)) => json!({"error": l}),
        Err(e) => err(&e),
    }
}

/// P06 timesheet entry rules and the database's own refusals.
async fn p06(db: &Db) -> Value {
    json!({
        "ok": add_timesheet(db, 1, 5, "2026-02-07", Decimal::new(650, 2)).await,
        "duplicate": add_timesheet(db, 1, 5, "2026-02-07", Decimal::new(400, 2)).await,
        "too_long": add_timesheet(db, 1, 5, "2026-02-08", Decimal::new(2500, 2)).await,
        "no_employee": add_timesheet(db, 999, 5, "2026-02-08", Decimal::new(400, 2)).await,
        "closed": add_timesheet(db, 1, 1, "2025-12-10", Decimal::new(400, 2)).await,
        "no_period": add_timesheet(db, 1, 99, "2026-02-08", Decimal::new(400, 2)).await,
    })
}

/// P07 retro adjustment: correct a closed period's hours, applied in the first open period.
async fn p07(db: &Db) -> Value {
    async fn retro(db: &Db, emp: i64, source: i64, delta: Decimal) -> Value {
        let r = db
            .transaction_with(imm(), async |tx| {
                let src = PayPeriod::find(Id::new(source)).on(tx).await?;
                if src.status != "closed" {
                    return Ok::<_, loco_orm::Error>(Err("not_closed"));
                }
                let Some(target) = PayPeriod::filter(
                    PayPeriod::status.eq("open") & PayPeriod::starts_on.gt(src.ends_on),
                )
                .order(PayPeriod::starts_on)
                .first()
                .on(tx)
                .await?
                else {
                    return Ok(Err("no_open_period"));
                };
                Adjustment::new()
                    .set(Adjustment::employee_id, emp)
                    .set(Adjustment::source_period_id, source)
                    .set(Adjustment::apply_period_id, *target.id.get())
                    .set(Adjustment::hours_delta, delta)
                    .set(Adjustment::note, "correction".to_string())
                    .create()
                    .on(tx)
                    .await?;
                let e = Employee::find(Id::new(emp)).on(tx).await?;
                let c = compute(tx, &e, *target.id.get()).await?.unwrap();
                Ok(Ok((target.label, c.gross, c.net)))
            })
            .await;
        match r {
            Ok(Ok((l, g, n))) => json!({"applied_in": l, "gross": dec(g, 2), "net": dec(n, 2)}),
            Ok(Err(l)) => json!({"error": l}),
            Err(e) => err(&e),
        }
    }
    let e1 = Employee::find(Id::new(1)).await.unwrap();
    let before = compute(db, &e1, 3).await.unwrap().unwrap();
    json!({
        "before": dec(before.gross, 2),
        "closed_source": retro(db, 1, 1, Decimal::new(225, 2)).await,
        "negative": retro(db, 1, 2, Decimal::new(-175, 2)).await,
        "open_source": retro(db, 1, 6, Decimal::ONE).await,
        "adjustments": Adjustment::query().count().await.unwrap(),
    })
}

/// P08 org-chart rollup (recursive CTE): payslips of period 2 per depth under employee 1.
async fn p08(_db: &Db) -> Value {
    let tree = || {
        Query::<OrgNode>::recursive_cte(
            Employee::filter(Employee::id.eq(Id::new(1))).select((Employee::id, val(0_i32))),
            |t| {
                t.join_on::<Employee, _, _>(Employee::manager_id.eq(OrgNode::id.raw()))
                    .select((Employee::id, OrgNode::depth + 1_i32))
            },
        )
    };
    let rows: Vec<(i32, i64, Option<Decimal>)> = tree()
        .join_on::<Payslip, _, _>(
            Payslip::employee_id.eq(OrgNode::id.raw()) & Payslip::period_id.eq(2),
        )
        .order(OrgNode::depth)
        .group(OrgNode::depth)
        .select((OrgNode::depth, count_of(Payslip::id), sum(Payslip::net)))
        .all()
        .await
        .unwrap();
    let heads: Vec<(i32, i64)> = tree()
        .order(OrgNode::depth)
        .group(OrgNode::depth)
        .select((OrgNode::depth, count_of(OrgNode::id)))
        .all()
        .await
        .unwrap();
    json!({
        "headcount": heads.iter().map(|(d, n)| json!({"depth": d, "n": n})).collect::<Vec<_>>(),
        "net": rows.iter().map(|(d, n, s)| json!({"depth": d, "slips": n, "net": dec(s.unwrap_or_default(), 2)})).collect::<Vec<_>>(),
    })
}

/// P09 hours per day of period 5 over a generated day series (days without hours give 0).
async fn p09(_db: &Db) -> Value {
    let days = Query::<DaySeries>::recursive_cte(select(val(day("2026-02-02"))), |d| {
        d.filter(DaySeries::day.lt(day("2026-02-15")))
            .select(add_days(DaySeries::day, 1))
    });
    let rows: Vec<(Date, i64, Option<Decimal>)> = days
        .left_join_on::<Timesheet, _, _>(
            Timesheet::worked_on.eq(DaySeries::day) & Timesheet::approved.eq(true),
        )
        .order(DaySeries::day)
        .group(DaySeries::day)
        .select((
            DaySeries::day,
            count_of(Timesheet::id),
            sum(Timesheet::hours),
        ))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(d, n, h)| json!({"day": d.to_string(), "entries": n, "hours": dec(h.unwrap_or_default(), 2)}))
            .collect(),
    )
}

/// P10 ranking inside each department by period-2 net: rank, dense_rank, running total, previous net.
async fn p10(_db: &Db) -> Value {
    let w = || {
        Window::new()
            .partition_by(Employee::dept)
            .order((Payslip::net.desc(), Employee::id.asc()))
    };
    type Row = (
        String,
        String,
        Decimal,
        i64,
        i64,
        Option<Decimal>,
        Option<Decimal>,
    );
    let rows: Vec<Row> = Payslip::query()
        .join_on::<Employee, _, _>(Payslip::employee_id.eq(Employee::id.raw()))
        .filter(Payslip::period_id.eq(2))
        .order((Employee::dept, Payslip::net.desc(), Employee::id.asc()))
        .select((
            Employee::dept,
            Employee::code,
            Payslip::net,
            rank().over(w()),
            dense_rank().over(w()),
            sum(Payslip::net).over(w()),
            lag(Payslip::net).over(w()),
        ))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .filter(|r| r.3 <= 2)
            .map(|(d, c, n, rk, dr, run, prev)| {
                json!({"dept": d, "code": c, "net": dec(*n, 2), "rank": rk, "dense": dr,
                       "running": dec(run.unwrap_or_default(), 2), "prev": prev.map(|p| dec(p, 2))})
            })
            .collect(),
    )
}

/// P11 audit: recompute each closed payslip's deductions from its stored gross and compare.
async fn p11(_db: &Db) -> Value {
    let slips = Payslip::query()
        .order((Payslip::period_id, Payslip::employee_id))
        .all()
        .await
        .unwrap();
    let (mut checked, mut bad) = (0i64, 0i64);
    let mut by_code: std::collections::BTreeMap<String, Decimal> = Default::default();
    for s in &slips {
        let deds: Vec<Deduction> = Deduction::filter(Deduction::employee_id.eq(s.employee_id))
            .all()
            .await
            .unwrap();
        let mut total = Decimal::ZERO;
        for d in &deds {
            let a = if d.kind == "flat" {
                r2(d.amount)
            } else {
                r2(s.gross * d.amount / Decimal::from(100))
            };
            *by_code.entry(d.code.clone()).or_default() += a;
            total += a;
        }
        checked += 1;
        if r2(s.deducted) != total || r2(s.net) != r2(s.gross) - total {
            bad += 1;
        }
    }
    json!({
        "checked": checked, "mismatched": bad,
        "by_code": by_code.iter().map(|(k, v)| (k.clone(), json!(dec(*v, 2)))).collect::<serde_json::Map<_, _>>(),
    })
}

/// P12 year-to-date net per employee with a named window over the closed periods.
async fn p12(_db: &Db) -> Value {
    type Row = (i64, String, Decimal, Option<Decimal>, Option<Decimal>);
    let rows: Vec<Row> = Payslip::query()
        .join_on::<PayPeriod, _, _>(Payslip::period_id.eq(PayPeriod::id.raw()))
        .filter(Payslip::employee_id.le(3))
        .window(
            "w",
            Window::new()
                .partition_by(Payslip::employee_id)
                .order(PayPeriod::starts_on),
        )
        .order((Payslip::employee_id, PayPeriod::starts_on))
        .select((
            Payslip::employee_id,
            PayPeriod::label,
            Payslip::net,
            sum(Payslip::net).over(Window::named("w")),
            lag(Payslip::net).over(Window::named("w")),
        ))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(e, l, n, ytd, prev)| {
                json!({"employee": e, "period": l, "net": dec(*n, 2), "ytd": dec(ytd.unwrap_or_default(), 2),
                       "change": prev.map(|p| dec(*n - p, 2))})
            })
            .collect(),
    )
}

/// P13 a close that fails half way (a stray payslip already exists) rolls back entirely.
async fn p13(db: &Db) -> Value {
    Payslip::new()
        .set(Payslip::employee_id, 2)
        .set(Payslip::period_id, 5)
        .set(Payslip::gross, Decimal::ONE)
        .set(Payslip::deducted, Decimal::ZERO)
        .set(Payslip::net, Decimal::ONE)
        .set(Payslip::created_at, now())
        .create()
        .await
        .unwrap();
    let result = close_period(db, 5).await;
    let p = PayPeriod::find(Id::new(5)).await.unwrap();
    json!({
        "result": result, "status": p.status,
        "payslips": Payslip::filter(Payslip::period_id.eq(5)).count().await.unwrap(),
    })
}

/// P14 close with one savepoint per employee: an employee whose deductions exceed their pay is
/// skipped (check violation), the others are paid and the period closes.
async fn p14(db: &Db) -> Value {
    Deduction::filter(Deduction::employee_id.eq(3) & Deduction::code.eq("health"))
        .change()
        .set(Deduction::amount, Decimal::new(999990000, 4))
        .update_all()
        .await
        .unwrap();
    let r = db
        .transaction_with(imm(), async |tx| {
            let p = PayPeriod::filter(PayPeriod::id.eq(Id::new(6)))
                .lock()
                .one()
                .on(tx)
                .await?;
            let (mut paid, mut skipped) = (0i64, vec![]);
            for e in Employee::filter(Employee::active.eq(true))
                .order(Employee::id)
                .all()
                .on(tx)
                .await?
            {
                let Some(c) = compute(tx, &e, 6).await? else {
                    continue;
                };
                let code = e.code.clone();
                let r = tx
                    .transaction(async |_sp| {
                        Payslip::new()
                            .set(Payslip::employee_id, *e.id.get())
                            .set(Payslip::period_id, 6)
                            .set(Payslip::gross, c.gross)
                            .set(Payslip::deducted, c.deducted)
                            .set(Payslip::net, c.net)
                            .set(Payslip::created_at, now())
                            .create()
                            .await
                    })
                    .await;
                match r {
                    Ok(_) => paid += 1,
                    Err(er) => skipped.push(json!({"code": code, "error": er.label()})),
                }
            }
            p.change()
                .set(PayPeriod::status, "closed".to_string())
                .set(PayPeriod::closed_at, Some(now()))
                .update()
                .on(tx)
                .await?;
            Ok::<_, loco_orm::Error>((paid, skipped))
        })
        .await;
    match r {
        Ok((paid, skipped)) => json!({
            "paid": paid, "skipped": skipped,
            "status": PayPeriod::find(Id::new(6)).await.unwrap().status,
            "payslips": Payslip::filter(Payslip::period_id.eq(6)).count().await.unwrap(),
        }),
        Err(e) => err(&e),
    }
}

/// The best paid employee of a period per department: a CTE of department peaks joined back.
#[model(table_name = "dept_peak", primary_key = none)]
pub struct DeptPeak {
    pub dept: String,
    pub peak: Option<Decimal>,
}

/// P15 top earner per department in period 2 (non-recursive CTE joined to payslips).
async fn p15(_db: &Db) -> Value {
    let peaks = Query::<DeptPeak>::cte(
        Payslip::query()
            .join_on::<Employee, _, _>(Payslip::employee_id.eq(Employee::id.raw()))
            .filter(Payslip::period_id.eq(2))
            .group(Employee::dept)
            .select((Employee::dept, max(Payslip::net))),
    );
    let rows: Vec<(String, String, Decimal)> = peaks
        .join_on::<Employee, _, _>(Employee::dept.eq(DeptPeak::dept))
        .join_on::<Payslip, _, _>(
            Payslip::employee_id.eq(Employee::id.raw())
                & Payslip::period_id.eq(2)
                & Payslip::net.eq(DeptPeak::peak),
        )
        .order(DeptPeak::dept)
        .select((DeptPeak::dept, Employee::code, Payslip::net))
        .all()
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(d, c, n)| json!({"dept": d, "code": c, "net": dec(*n, 2)}))
            .collect(),
    )
}
