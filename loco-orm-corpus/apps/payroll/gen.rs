//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale)`.
//! Periods 1 and 2 are closed with payslips, 3-6 are open (a backlog of late closes). NOW is 2026-03-01 12:00 UTC.

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use rust_decimal::{Decimal, RoundingStrategy};
use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00.000000";

const DEPTS: &[&str] = &["eng", "ops", "sales", "support"];

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

fn r2(x: Decimal) -> Decimal {
    x.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

struct Ded {
    flat: bool,
    amount: Decimal,
}

/// Gross for the hours of one period (8h regular per day, the rest at 1.5), plus retro hours at the plain rate.
fn pay(
    rate: Decimal,
    hours: &[Decimal],
    retro: Decimal,
    deds: &[Ded],
) -> (Decimal, Decimal, Decimal) {
    let eight = Decimal::from(8);
    let (mut reg, mut ot) = (Decimal::ZERO, Decimal::ZERO);
    for h in hours {
        reg += (*h).min(eight);
        ot += (*h - eight).max(Decimal::ZERO);
    }
    let gross = r2(reg * rate + ot * rate * Decimal::new(15, 1) + retro * rate);
    let ded: Decimal = deds
        .iter()
        .map(|x| {
            if x.flat {
                r2(x.amount)
            } else {
                r2(gross * x.amount / Decimal::from(100))
            }
        })
        .sum();
    (gross, ded, gross - ded)
}

pub async fn seed(url: &str, _seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    seed_base(url, _seed, scale).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str, _seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    let n = 12 * scale.max(1) as i64;

    let periods = [
        (1i64, "2025-12a", d(2025, 12, 8), d(2025, 12, 21), "closed"),
        (2, "2025-12b", d(2025, 12, 22), d(2026, 1, 4), "closed"),
        (3, "2026-01a", d(2026, 1, 5), d(2026, 1, 18), "open"),
        (4, "2026-01b", d(2026, 1, 19), d(2026, 2, 1), "open"),
        (5, "2026-02a", d(2026, 2, 2), d(2026, 2, 15), "open"),
        (6, "2026-02b", d(2026, 2, 16), d(2026, 3, 1), "open"),
    ];
    for (id, label, a, b, st) in periods {
        let closed = if st == "closed" {
            Some(format!("{} 17:00:00.000000", b))
        } else {
            None
        };
        sqlx::query("INSERT INTO pay_periods (id,label,starts_on,ends_on,status,closed_at) VALUES (?,?,?,?,?,?)")
            .bind(id).bind(label).bind(a.to_string()).bind(b.to_string()).bind(st).bind(closed)
            .execute(&mut *tx).await?;
    }

    let mut rates = vec![];
    for id in 1..=n {
        let rate = Decimal::new(1800 + (id * 377) % 3200, 2);
        rates.push(rate);
        let mgr = if id == 1 {
            None
        } else {
            Some((id - 2) / 3 + 1)
        };
        sqlx::query("INSERT INTO employees (id,code,name,dept,manager_id,hourly_rate,active,hired_on) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(format!("E{id:03}")).bind(format!("Employee {id}"))
            .bind(DEPTS[(id % 4) as usize]).bind(mgr).bind(rate.to_string())
            .bind(id != 11).bind((d(2020, 1, 6) + Duration::days(id * 97)).to_string())
            .execute(&mut *tx).await?;
    }

    let mut deds: Vec<Vec<(String, Ded)>> = vec![];
    let mut did = 0i64;
    for id in 1..=n {
        let mut v = vec![(
            "health".to_string(),
            Ded {
                flat: true,
                amount: Decimal::new(355000, 4),
            },
        )];
        if id % 2 == 0 {
            v.push((
                "pension".into(),
                Ded {
                    flat: false,
                    amount: Decimal::new(45000, 4),
                },
            ));
        }
        if DEPTS[(id % 4) as usize] == "ops" {
            v.push((
                "union".into(),
                Ded {
                    flat: true,
                    amount: Decimal::new(120000, 4),
                },
            ));
        }
        if id % 5 == 0 {
            v.push((
                "garnish".into(),
                Ded {
                    flat: false,
                    amount: Decimal::new(72500, 4),
                },
            ));
        }
        for (code, x) in &v {
            did += 1;
            sqlx::query(
                "INSERT INTO deductions (id,employee_id,code,kind,amount) VALUES (?,?,?,?,?)",
            )
            .bind(did)
            .bind(id)
            .bind(code)
            .bind(if x.flat { "flat" } else { "pct" })
            .bind(x.amount.to_string())
            .execute(&mut *tx)
            .await?;
        }
        deds.push(v);
    }

    // timesheets: weekdays of each period; P4 only its first week; the inactive employee 11 only P1
    let mut tid = 0i64;
    let mut hours: Vec<Vec<Vec<Decimal>>> = vec![vec![vec![]; 6]; n as usize];
    for (pid, _, a, b, _) in periods {
        let mut day = a;
        while day <= b {
            let wk = day.weekday();
            let weekday = !matches!(wk, Weekday::Sat | Weekday::Sun);
            let in_p4 = pid != 6 || day <= d(2026, 2, 20);
            if weekday && in_p4 {
                let ord = day.num_days_from_ce() as i64;
                for id in 1..=n {
                    if id == 11 && pid > 1 {
                        continue;
                    }
                    if (id * 31 + ord * 5) % 11 == 0 {
                        continue;
                    }
                    let h = Decimal::new((16 + (id * 13 + ord * 7) % 29) * 25, 2);
                    let approved = (ord * id) % 17 != 0;
                    tid += 1;
                    sqlx::query("INSERT INTO timesheets (id,employee_id,period_id,worked_on,hours,approved) VALUES (?,?,?,?,?,?)")
                        .bind(tid).bind(id).bind(pid).bind(day.to_string()).bind(h.to_string()).bind(approved)
                        .execute(&mut *tx).await?;
                    if approved {
                        hours[(id - 1) as usize][(pid - 1) as usize].push(h);
                    }
                }
            }
            day += Duration::days(1);
        }
    }

    // payslips of the two closed periods
    let mut sid = 0i64;
    for pid in 1..=2i64 {
        for id in 1..=n {
            let hs = &hours[(id - 1) as usize][(pid - 1) as usize];
            if hs.is_empty() {
                continue;
            }
            let dd: Vec<Ded> = deds[(id - 1) as usize]
                .iter()
                .map(|(_, x)| Ded {
                    flat: x.flat,
                    amount: x.amount,
                })
                .collect();
            let (g, de, net) = pay(rates[(id - 1) as usize], hs, Decimal::ZERO, &dd);
            sid += 1;
            sqlx::query("INSERT INTO payslips (id,employee_id,period_id,gross,deducted,net,created_at) VALUES (?,?,?,?,?,?,?)")
                .bind(sid).bind(id).bind(pid).bind(g.to_string()).bind(de.to_string()).bind(net.to_string()).bind(NOW)
                .execute(&mut *tx).await?;
        }
    }

    // retro adjustments against the closed periods, applied in period 3
    for (i, (emp, src, delta, note)) in [
        (2i64, 1i64, "3.50", "missed overtime"),
        (3, 2, "-1.25", "overpaid break"),
        (5, 1, "0.75", "late approval"),
    ]
    .into_iter()
    .enumerate()
    {
        sqlx::query("INSERT INTO adjustments (id,employee_id,source_period_id,apply_period_id,hours_delta,note) VALUES (?,?,?,?,?,?)")
            .bind(i as i64 + 1).bind(emp).bind(src).bind(3i64).bind(delta).bind(note)
            .execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(())
}
