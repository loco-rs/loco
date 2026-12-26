//! Deterministic hand-written seed over raw sqlx (CONVENTIONS section 1). Every rate is exact in
//! binary, so SQLite's doubles see the same ties as exact decimals. NOW is 2026-03-01 12:00:00Z.

#[path = "../seedvary.rs"]
mod seedvary;

use sqlx::{Connection, SqliteConnection};

pub const NOW_SECS: i64 = 1_772_366_400; // 2026-03-01T12:00:00Z

const CURRENCIES: &[(&str, i32)] = &[("USD", 2), ("EUR", 2), ("GBP", 2), ("JPY", 0), ("KWD", 3)];

// USD per 1 unit; none on 2026-02-28 and 2026-03-01 (a weekend: the 02-27 rate applies).
const RATES: &[(&str, &str, &str)] = &[
    ("USD", "2026-02-26", "1"),
    ("USD", "2026-02-27", "1"),
    ("EUR", "2026-02-26", "1.125"),
    ("EUR", "2026-02-27", "1.0625"),
    ("GBP", "2026-02-26", "1.25"),
    ("GBP", "2026-02-27", "1.1875"),
    ("JPY", "2026-02-26", "0.0078125"),
    ("JPY", "2026-02-27", "0.00625"),
    ("KWD", "2026-02-26", "3.25"),
    ("KWD", "2026-02-27", "3.125"),
];

// (ref, merchant, currency, amount, captured, status, placed_on)
const PAYMENTS: &[(&str, &str, &str, &str, &str, &str, &str)] = &[
    (
        "p-001",
        "acme",
        "USD",
        "100.0000",
        "0",
        "authorized",
        "2026-02-27",
    ),
    (
        "p-002",
        "acme",
        "EUR",
        "19.9900",
        "0",
        "authorized",
        "2026-02-27",
    ),
    (
        "p-003",
        "acme",
        "EUR",
        "0.0400",
        "0",
        "authorized",
        "2026-02-27",
    ),
    (
        "p-004",
        "globex",
        "GBP",
        "250.7500",
        "0",
        "authorized",
        "2026-02-27",
    ),
    (
        "p-005",
        "globex",
        "JPY",
        "15000.0000",
        "0",
        "authorized",
        "2026-02-27",
    ),
    (
        "p-006",
        "globex",
        "JPY",
        "1234.0000",
        "0",
        "authorized",
        "2026-02-26",
    ),
    (
        "p-007",
        "acme",
        "KWD",
        "12.1250",
        "0",
        "authorized",
        "2026-02-27",
    ),
    (
        "p-008",
        "initech",
        "KWD",
        "0.2500",
        "0",
        "authorized",
        "2026-02-26",
    ),
    (
        "p-009",
        "initech",
        "USD",
        "3.0000",
        "0",
        "authorized",
        "2026-02-26",
    ),
    (
        "p-010",
        "initech",
        "EUR",
        "7.7500",
        "0",
        "authorized",
        "2026-02-26",
    ),
    (
        "p-011",
        "acme",
        "GBP",
        "99.9900",
        "0",
        "authorized",
        "2026-02-27",
    ),
    (
        "p-012",
        "globex",
        "USD",
        "45.5000",
        "0",
        "authorized",
        "2026-02-27",
    ),
    (
        "p-014",
        "acme",
        "EUR",
        "0.0400",
        "0",
        "authorized",
        "2026-02-27",
    ),
    (
        "p-015",
        "acme",
        "EUR",
        "0.0400",
        "0",
        "authorized",
        "2026-02-27",
    ),
];

pub async fn seed(url: &str) -> Result<(), sqlx::Error> {
    seed_base(url).await?;
    seedvary::vary(url).await
}

async fn seed_base(url: &str) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (code, exp) in CURRENCIES {
        sqlx::query("INSERT INTO currencies (code, exponent) VALUES (?,?)")
            .bind(code)
            .bind(exp)
            .execute(&mut *tx)
            .await?;
    }
    for (cur, at, rate) in RATES {
        sqlx::query("INSERT INTO fx_rates (currency, as_of, usd_per_unit) VALUES (?,?,?)")
            .bind(cur)
            .bind(at)
            .bind(rate)
            .execute(&mut *tx)
            .await?;
    }
    for (r, m, cur, amt, cap, st, on) in PAYMENTS {
        sqlx::query("INSERT INTO payments (reference, merchant, currency, amount, captured, status, placed_on) VALUES (?,?,?,?,?,?,?)")
            .bind(r).bind(m).bind(cur).bind(amt).bind(cap).bind(st).bind(on)
            .execute(&mut *tx).await?;
    }
    tx.commit().await
}
