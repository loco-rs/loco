//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale, shape-set)`.
//! Follows SPEC section 5. Money is kept in integer cents (usage quantities in thousandths) so the
//! generator never touches a float. Timestamps are written in the text form `NOW` uses.

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::{Duration, NaiveDate};
use sqlx::{Connection, SqliteConnection};

#[allow(dead_code)]
pub const NOW: &str = "2026-03-15 12:00:00.000000";

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

fn cents(c: i64) -> String {
    format!(
        "{}{}.{:02}",
        if c < 0 { "-" } else { "" },
        c.abs() / 100,
        c.abs() % 100
    )
}

fn milli(q: i64) -> String {
    format!(
        "{}{}.{:03}",
        if q < 0 { "-" } else { "" },
        q.abs() / 1000,
        q.abs() % 1000
    )
}

fn ts(date: NaiveDate, h: u32, mi: u32, s: u32, us: u32) -> String {
    format!("{date} {h:02}:{mi:02}:{s:02}.{us:06}")
}

fn at(date: NaiveDate, h: u32) -> String {
    ts(date, h, 0, 0, 0)
}

fn tax(c: i64) -> i64 {
    let q = (2 * c.abs() * 825 + 10000) / 20000;
    if c < 0 {
        -q
    } else {
        q
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// (id, code, name, price cents, usage unit price e4, included thousandths, active)
type PlanRow = (i64, &'static str, &'static str, i64, Option<i64>, i64, bool);
const PLANS: &[PlanRow] = &[
    (1, "free", "Free", 0, None, 0, true),
    (2, "starter", "Starter", 2900, Some(100), 1_000_000, true),
    (3, "pro", "Pro", 9900, Some(80), 10_000_000, true),
    (4, "scale", "Scale", 29900, Some(50), 50_000_000, true),
    (5, "legacy", "Legacy", 4900, Some(125), 2_000_000, false),
];

fn e4(v: i64) -> String {
    format!("{}.{:04}", v / 10_000, v % 10_000)
}

pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    seed_base(url, seed, scale).await?;
    seedvary::vary_tables(
        url,
        &[
            "plans",
            "tenants",
            "subscriptions",
            "invoices",
            "invoice_items",
            "usage_events",
            "payments",
        ],
    )
    .await
}

async fn seed_base(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    let t0 = "2025-09-01 09:30:00.000000";

    for (id, code, name, price, uup, inc, active) in PLANS {
        sqlx::query("INSERT INTO plans (id, code, name, price, usage_unit_price, included_units, active, created_at) VALUES (?,?,?,?,?,?,?,?)")
            .bind(id).bind(code).bind(name).bind(cents(*price))
            .bind(uup.map(e4))
            .bind(milli(*inc)).bind(active).bind("2025-01-01 00:00:00.000000")
            .execute(&mut *tx).await?;
    }

    // (id, slug, name, status, deleted_at, lock_version, updated_at)
    type TenantRow<'a> = (
        i64,
        &'a str,
        &'a str,
        &'a str,
        Option<&'a str>,
        i64,
        &'a str,
    );
    let tenants: &[TenantRow] = &[
        (1, "acme", "Acme Corp", "active", None, 0, t0),
        (2, "globex", "Globex", "active", None, 0, t0),
        (3, "initech", "Initech", "suspended", None, 0, t0),
        (
            4,
            "umbrella",
            "Umbrella",
            "active",
            Some("2026-02-01 08:00:00.000000"),
            1,
            "2026-02-01 08:00:00.000000",
        ),
        (5, "hooli", "Hooli", "active", None, 0, t0),
    ];
    for (id, slug, name, status, del, lv, upd) in tenants {
        sqlx::query("INSERT INTO tenants (id, slug, name, status, billing_currency, lock_version, deleted_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?)")
            .bind(id).bind(slug).bind(name).bind(status).bind("USD").bind(lv).bind(del).bind(t0).bind(upd)
            .execute(&mut *tx).await?;
    }

    // (id, tenant, plan, status, seats, start, end, canceled_at)
    type SubRow<'a> = (
        i64,
        i64,
        i64,
        &'a str,
        i64,
        NaiveDate,
        NaiveDate,
        Option<&'a str>,
    );
    let subs: Vec<SubRow> = vec![
        (1, 1, 3, "active", 5, d(2026, 3, 1), d(2026, 3, 31), None),
        (2, 2, 2, "active", 3, d(2026, 3, 1), d(2026, 3, 31), None),
        (3, 3, 2, "past_due", 2, d(2026, 3, 1), d(2026, 3, 31), None),
        (
            4,
            4,
            3,
            "canceled",
            4,
            d(2026, 2, 1),
            d(2026, 2, 28),
            Some("2026-02-01 08:00:00.000000"),
        ),
        (5, 5, 4, "active", 10, d(2026, 3, 1), d(2026, 3, 31), None),
        (
            6,
            1,
            2,
            "canceled",
            2,
            d(2025, 9, 1),
            d(2025, 9, 30),
            Some("2025-10-01 00:00:00.000000"),
        ),
    ];
    for (id, t, p, st, seats, a, b, can) in &subs {
        sqlx::query("INSERT INTO subscriptions (id, tenant_id, plan_id, status, seats, period_start, period_end, canceled_at, lock_version, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,0,?,?)")
            .bind(id).bind(t).bind(p).bind(st).bind(seats).bind(a.to_string()).bind(b.to_string()).bind(can).bind(t0).bind(t0)
            .execute(&mut *tx).await?;
    }

    // invoices
    let months: Vec<(i32, u32)> = vec![
        (2025, 9),
        (2025, 10),
        (2025, 11),
        (2025, 12),
        (2026, 1),
        (2026, 2),
    ];
    let mut inv_id = 0i64;
    let mut item_id = 0i64;
    let mut pay_id = 0i64;
    for t in [1i64, 2, 3, 5] {
        let sub = match t {
            1 => 1,
            2 => 2,
            3 => 3,
            _ => 5,
        };
        for (y, m) in &months {
            inv_id += 1;
            let (ny, nm) = if *m == 12 { (*y + 1, 1) } else { (*y, *m + 1) };
            let start = d(*y, *m, 1);
            let end = d(ny, nm, 1) - Duration::days(1);
            let plan_cents = match t {
                1 if (*y, *m) == (2025, 9) => 2900,
                1 => 9900,
                2 | 3 => 2900,
                _ => 29900,
            };
            let usage: Option<(i64, i64, i64)> = match (t, *y, *m) {
                (1, 2026, 2) => Some((2_500_000, 80, 2000)),
                (2, 2026, 2) => Some((400_000, 100, 400)),
                _ => None,
            };
            let subtotal = plan_cents + usage.map(|u| u.2).unwrap_or(0);
            let tx_ = tax(subtotal);
            let total = subtotal + tx_;
            let draft = t == 5 && (*y, *m) == (2026, 2);
            let status = if draft {
                "draft"
            } else if (t == 1 && (*y, *m) == (2026, 2)) || (t == 3 && ((*y, *m) >= (2025, 12))) {
                "open"
            } else {
                "paid"
            };
            let paid = if status == "paid" {
                total
            } else if t == 3 && (*y, *m) == (2026, 1) {
                1000
            } else {
                0
            };
            let issued_d = d(ny, nm, 1);
            let issued = if draft { None } else { Some(at(issued_d, 9)) };
            let due = if draft {
                None
            } else {
                Some(d(ny, nm, 15).to_string())
            };
            let created = issued.clone().unwrap_or_else(|| at(issued_d, 9));
            sqlx::query("INSERT INTO invoices (id, tenant_id, subscription_id, number, status, period_start, period_end, subtotal, tax, total, amount_paid, issued_at, due_on, created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
                .bind(inv_id).bind(t).bind(sub).bind(format!("INV-{t}-{y}-{m:02}")).bind(status)
                .bind(start.to_string()).bind(end.to_string())
                .bind(cents(subtotal)).bind(cents(tx_)).bind(cents(total)).bind(cents(paid))
                .bind(&issued).bind(&due).bind(&created)
                .execute(&mut *tx).await?;
            item_id += 1;
            sqlx::query("INSERT INTO invoice_items (id, tenant_id, invoice_id, kind, description, quantity, unit_price, amount, created_at) VALUES (?,?,?,?,?,?,?,?,?)")
                .bind(item_id).bind(t).bind(inv_id).bind("plan").bind(format!("Plan {y}-{m:02}"))
                .bind("1.000").bind(format!("{}.{:04}", plan_cents / 100, (plan_cents % 100) * 100)).bind(cents(plan_cents)).bind(&created)
                .execute(&mut *tx).await?;
            if let Some((q, u, amt)) = usage {
                item_id += 1;
                sqlx::query("INSERT INTO invoice_items (id, tenant_id, invoice_id, kind, description, quantity, unit_price, amount, created_at) VALUES (?,?,?,?,?,?,?,?,?)")
                    .bind(item_id).bind(t).bind(inv_id).bind("usage").bind(format!("API calls overage {y}-{m:02}"))
                    .bind(milli(q)).bind(e4(u)).bind(cents(amt)).bind(&created)
                    .execute(&mut *tx).await?;
            }
            if paid > 0 {
                pay_id += 1;
                let rec = at(issued_d + Duration::days(2), 10);
                sqlx::query("INSERT INTO payments (id, tenant_id, invoice_id, amount, method, received_at, created_at) VALUES (?,?,?,?,?,?,?)")
                    .bind(pay_id).bind(t).bind(inv_id).bind(cents(paid)).bind("card").bind(&rec).bind(&rec)
                    .execute(&mut *tx).await?;
            }
        }
    }
    // invoice 25: t1 March draft
    inv_id += 1;
    let sub = 99_00i64;
    let t_ = tax(sub);
    let created = at(d(2026, 3, 1), 0);
    sqlx::query("INSERT INTO invoices (id, tenant_id, subscription_id, number, status, period_start, period_end, subtotal, tax, total, amount_paid, issued_at, due_on, created_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?)")
        .bind(inv_id).bind(1).bind(1).bind("INV-1-2026-03").bind("draft")
        .bind("2026-03-01").bind("2026-03-31")
        .bind(cents(sub)).bind(cents(t_)).bind(cents(sub + t_)).bind("0.00")
        .bind(None::<String>).bind(None::<String>).bind(&created)
        .execute(&mut *tx).await?;
    item_id += 1;
    sqlx::query("INSERT INTO invoice_items (id, tenant_id, invoice_id, kind, description, quantity, unit_price, amount, created_at) VALUES (?,?,?,?,?,?,?,?,?)")
        .bind(item_id).bind(1).bind(inv_id).bind("plan").bind("Plan 2026-03")
        .bind("1.000").bind("99.0000").bind("99.00").bind(&created)
        .execute(&mut *tx).await?;

    // credits
    let credits: &[(i64, i64, i64, &str, &str)] = &[
        (1, 1, 5000, "goodwill", "2026-01-10 10:00:00.000000"),
        (2, 1, -2000, "applied", "2026-02-01 09:00:00.000000"),
        (3, 1, 1500, "referral", "2026-02-20 14:30:00.000000"),
        (4, 1, 500, "promo", "2026-02-20 14:30:00.000000"),
        (5, 2, 10000, "migration", "2026-02-05 00:00:00.000000"),
    ];
    for (id, t, a, r, at_) in credits {
        sqlx::query(
            "INSERT INTO credits (id, tenant_id, amount, reason, created_at) VALUES (?,?,?,?,?)",
        )
        .bind(id)
        .bind(t)
        .bind(cents(*a))
        .bind(r)
        .bind(at_)
        .execute(&mut *tx)
        .await?;
    }

    // usage anchors
    type AnchorRow<'a> = (i64, i64, i64, i64, &'a str, Option<&'a str>);
    let anchors: &[AnchorRow] = &[
        (1, 1, 1, 3000, "2026-01-31 23:59:59.999999", None),
        (2, 1, 1, 5000, "2026-02-01 00:00:00.000000", None),
        (
            3,
            1,
            1,
            1000,
            "2026-03-14 10:00:00.000000",
            Some("k-existing"),
        ),
        (4, 2, 2, 7000, "2026-02-28 23:59:59.999999", None),
        (5, 2, 2, 11000, "2026-03-01 00:00:00.000000", None),
        (6, 2, 2, 13000, "2026-03-01 00:00:00.000001", None),
    ];
    for (id, t, s, q, at_, key) in anchors {
        sqlx::query("INSERT INTO usage_events (id, tenant_id, subscription_id, metric, quantity, occurred_at, idempotency_key) VALUES (?,?,?,'api_calls',?,?,?)")
            .bind(id).bind(t).bind(s).bind(milli(*q)).bind(at_).bind(key)
            .execute(&mut *tx).await?;
    }

    // generated usage
    let mut rng = Lcg(seed);
    let mut ev = 1000i64;
    let base = [100i64, 250, 50, 100, 500];
    for t in 1i64..=5 {
        let last = if t == 4 {
            d(2026, 1, 31)
        } else {
            d(2026, 3, 14)
        };
        let mut day = d(2026, 1, 15);
        let mut idx = 0i64;
        while day <= last {
            let n = (1 + rng.next(2)) as u32 * scale;
            for _ in 0..n {
                let h = 1 + rng.next(22) as u32;
                let mi = rng.next(60) as u32;
                let s = rng.next(60) as u32;
                let flag = rng.next(2);
                let us = rng.next(1_000_000) as u32;
                let a = rng.next(900) as i64;
                let b = rng.next(8) as i64;
                let q = (100 + a) * 1000 + b * 125;
                sqlx::query("INSERT INTO usage_events (id, tenant_id, subscription_id, metric, quantity, occurred_at, idempotency_key) VALUES (?,?,?,'api_calls',?,?,NULL)")
                    .bind(ev).bind(t).bind(t).bind(milli(q))
                    .bind(ts(day, h, mi, s, if flag == 1 { us } else { 0 }))
                    .execute(&mut *tx).await?;
                ev += 1;
            }
            let q = base[(t - 1) as usize] + (idx % 3);
            sqlx::query("INSERT INTO usage_events (id, tenant_id, subscription_id, metric, quantity, occurred_at, idempotency_key) VALUES (?,?,?,'storage_gb',?,?,NULL)")
                .bind(ev).bind(t).bind(t).bind(milli(q)).bind(at(day, 12))
                .execute(&mut *tx).await?;
            ev += 1;
            day += Duration::days(1);
            idx += 1;
        }
    }
    tx.commit().await?;
    Ok(())
}
