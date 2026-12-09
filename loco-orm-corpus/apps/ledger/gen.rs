//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale, shape-set)`.
//! Pilot slice: anchor currencies, books and the chart of accounts (SPEC 5.1). Timestamps are
//! written exactly as `NOW` (CONVENTIONS section 2) in the text form ActiveRecord reads.

use sqlx::{Connection, SqliteConnection};

pub const NOW: &str = "2026-03-01 12:00:00.000000";

const CURRENCIES: &[(&str, &str, i16)] = &[
    ("USD", "US Dollar", 2),
    ("EUR", "Euro", 2),
    ("GBP", "Pound Sterling", 2),
    ("JPY", "Yen", 0),
    ("KWD", "Kuwaiti Dinar", 3),
];

const BOOKS: &[(i64, &str, &str, &str)] = &[
    (1, "acme-us", "Acme US", "USD"),
    (2, "acme-eu", "Acme EU", "EUR"),
    (3, "acme-jp", "Acme JP", "JPY"),
];

/// (id, book, code, name, kind, currency, parent id, is_header, allow_negative, overdraft_group, closed_at)
type Acct = (
    i64,
    i64,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Option<i64>,
    bool,
    bool,
    Option<&'static str>,
    Option<&'static str>,
);

fn chart() -> Vec<Acct> {
    let mut v: Vec<Acct> = vec![
        (
            1, 1, "1", "Assets", "asset", "USD", None, true, true, None, None,
        ),
        (
            2,
            1,
            "2",
            "Liabilities",
            "liability",
            "USD",
            None,
            true,
            true,
            None,
            None,
        ),
        (
            3,
            1,
            "21",
            "Customer wallets",
            "liability",
            "USD",
            Some(2),
            true,
            true,
            None,
            None,
        ),
        (
            4, 1, "3", "Equity", "equity", "USD", None, true, true, None, None,
        ),
        (
            5, 1, "4", "Revenue", "revenue", "USD", None, true, true, None, None,
        ),
        (
            6, 1, "5", "Expenses", "expense", "USD", None, true, true, None, None,
        ),
        (
            7,
            1,
            "1000",
            "Cash",
            "asset",
            "USD",
            Some(1),
            false,
            true,
            None,
            None,
        ),
        (
            8,
            1,
            "1100",
            "Receivables",
            "asset",
            "USD",
            Some(1),
            false,
            true,
            None,
            None,
        ),
        (
            9,
            1,
            "1200",
            "EUR bank",
            "asset",
            "EUR",
            Some(1),
            false,
            true,
            None,
            None,
        ),
        (
            10,
            1,
            "2900",
            "FX clearing USD",
            "liability",
            "USD",
            Some(2),
            false,
            true,
            None,
            None,
        ),
        (
            11,
            1,
            "2901",
            "FX clearing EUR",
            "liability",
            "EUR",
            Some(2),
            false,
            true,
            None,
            None,
        ),
        (
            12,
            1,
            "3000",
            "Retained earnings",
            "equity",
            "USD",
            Some(4),
            false,
            true,
            None,
            None,
        ),
        (
            13,
            1,
            "4000",
            "Sales",
            "revenue",
            "USD",
            Some(5),
            false,
            true,
            None,
            None,
        ),
        (
            14,
            1,
            "4100",
            "Fees",
            "revenue",
            "USD",
            Some(5),
            false,
            true,
            None,
            None,
        ),
        (
            15,
            1,
            "5000",
            "Cost of sales",
            "expense",
            "USD",
            Some(6),
            false,
            true,
            None,
            None,
        ),
        (
            16,
            1,
            "5100",
            "Cost centre A",
            "expense",
            "USD",
            Some(6),
            false,
            true,
            None,
            None,
        ),
        (
            17,
            1,
            "5101",
            "Cost centre B",
            "expense",
            "USD",
            Some(6),
            false,
            true,
            None,
            None,
        ),
        (
            18,
            1,
            "5102",
            "Cost centre C",
            "expense",
            "USD",
            Some(6),
            false,
            true,
            None,
            None,
        ),
        (
            19,
            1,
            "9000",
            "Suspense",
            "asset",
            "USD",
            Some(1),
            false,
            true,
            None,
            None,
        ),
        (
            20,
            1,
            "W-ALICE",
            "Wallet Alice",
            "liability",
            "USD",
            Some(3),
            false,
            false,
            None,
            None,
        ),
        (
            21,
            1,
            "W-BOB",
            "Wallet Bob",
            "liability",
            "USD",
            Some(3),
            false,
            false,
            None,
            None,
        ),
        (
            22,
            1,
            "W-CAROL",
            "Wallet Carol",
            "liability",
            "USD",
            Some(3),
            false,
            false,
            None,
            None,
        ),
        (
            23,
            1,
            "W-JOINT-A",
            "Wallet Joint A",
            "liability",
            "USD",
            Some(3),
            false,
            true,
            Some("joint-1"),
            None,
        ),
        (
            24,
            1,
            "W-JOINT-B",
            "Wallet Joint B",
            "liability",
            "USD",
            Some(3),
            false,
            true,
            Some("joint-1"),
            None,
        ),
        (
            25,
            1,
            "W-CLOSED",
            "Wallet Closed",
            "liability",
            "USD",
            Some(3),
            false,
            true,
            None,
            Some("2025-06-30 00:00:00.000000"),
        ),
    ];
    v.extend([
        (
            26, 2, "1000", "Cash", "asset", "EUR", None, false, true, None, None,
        ),
        (
            27, 2, "4000", "Sales", "revenue", "EUR", None, false, true, None, None,
        ),
        (
            28, 3, "1000", "Cash", "asset", "JPY", None, false, true, None, None,
        ),
        (
            29, 3, "4000", "Sales", "revenue", "JPY", None, false, true, None, None,
        ),
    ]);
    v
}

/// Seed `url` (a `sqlite:` URL whose schema Loco's migrations already created).
pub async fn seed(url: &str, _seed: u64, _scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    for (code, name, minor) in CURRENCIES {
        sqlx::query("INSERT INTO currencies (code, name, minor_units) VALUES (?, ?, ?)")
            .bind(code)
            .bind(name)
            .bind(minor)
            .execute(&mut c)
            .await?;
    }
    for (id, slug, name, cur) in BOOKS {
        sqlx::query("INSERT INTO books (id, slug, name, base_currency, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(id).bind(slug).bind(name).bind(cur).bind(NOW).bind(NOW).execute(&mut c).await?;
    }
    for (id, book, code, name, kind, cur, parent, header, neg, group, closed) in chart() {
        sqlx::query("INSERT INTO accounts (id, book_id, code, name, kind, currency, parent_id, is_header, allow_negative, overdraft_group, balance, entries_count, lock_version, closed_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,0,0,0,?,?,?)")
            .bind(id).bind(book).bind(code).bind(name).bind(kind).bind(cur).bind(parent)
            .bind(header).bind(neg).bind(group).bind(closed).bind(NOW).bind(NOW)
            .execute(&mut c).await?;
    }
    Ok(())
}
