//! Deterministic seed generator over raw sqlx (CONVENTIONS section 1): `(seed, scale, shape-set)`.
//! Pilot slice: anchor currencies, books and the chart of accounts (SPEC 5.1). Timestamps are
//! written exactly as `NOW` (CONVENTIONS section 2) in the text form ActiveRecord reads.

#[path = "../seedvary.rs"]
mod seedvary;

use chrono::{Datelike, Duration, NaiveDate};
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

/// Amounts are integers in units of 1e-4 so the generator never touches a float.
fn amt(e4: i64) -> String {
    format!(
        "{}{}.{:04}",
        if e4 < 0 { "-" } else { "" },
        e4.abs() / 10_000,
        e4.abs() % 10_000
    )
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

struct J {
    id: i64,
    book: i64,
    r#ref: Option<String>,
    desc: String,
    date: NaiveDate,
    posted: bool,
    reverses: Option<i64>,
    lines: Vec<(&'static str, i64)>, // (account code in the journal's book, amount e4)
}

fn d(y: i32, m: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, day).unwrap()
}

fn month_end(y: i32, m: u32) -> NaiveDate {
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    d(ny, nm, 1) - Duration::days(1)
}

/// Anchor journals (SPEC 5.1) then generated history (2023-01 to 2026-02, 20 a month, acme-us).
fn journals(seed: u64, scale: u32) -> Vec<J> {
    let j = |id, book, r: &str, date, posted, reverses, lines: Vec<(&'static str, i64)>| J {
        id,
        book,
        r#ref: Some(r.to_owned()),
        desc: r.to_owned(),
        date,
        posted,
        reverses,
        lines,
    };
    let mut v = vec![
        j(
            1,
            1,
            "anchor-j-1",
            d(2026, 2, 10),
            true,
            None,
            vec![("1100", 2_500_000), ("4000", -2_500_000)],
        ),
        j(
            2,
            1,
            "anchor-j-2",
            d(2026, 2, 11),
            true,
            None,
            vec![("5000", 800_000), ("1000", -800_000)],
        ),
        j(
            3,
            1,
            "anchor-j-3",
            d(2026, 1, 20),
            true,
            None,
            vec![("1000", 400_000), ("4100", -400_000)],
        ),
        j(
            4,
            1,
            "anchor-j-3-rev",
            d(2026, 2, 1),
            true,
            Some(3),
            vec![("1000", -400_000), ("4100", 400_000)],
        ),
        j(
            5,
            1,
            "anchor-j-pending",
            d(2026, 2, 15),
            false,
            None,
            vec![("1100", 100_000), ("4000", -100_000)],
        ),
        j(
            6,
            1,
            "anchor-j-fx",
            d(2026, 2, 20),
            true,
            None,
            vec![
                ("1200", 1_000_000),
                ("2901", -1_000_000),
                ("2900", 1_082_500),
                ("1000", -1_082_500),
            ],
        ),
        j(
            7,
            3,
            "anchor-jp-1",
            d(2026, 1, 15),
            true,
            None,
            vec![("1000", 15_000_000), ("4000", -15_000_000)],
        ),
        j(
            10,
            1,
            "fund-W-ALICE",
            d(2026, 1, 5),
            true,
            None,
            vec![("1000", 10_000_000), ("W-ALICE", -10_000_000)],
        ),
        j(
            11,
            1,
            "fund-W-BOB",
            d(2026, 1, 5),
            true,
            None,
            vec![("1000", 5_000_000), ("W-BOB", -5_000_000)],
        ),
        j(
            12,
            1,
            "fund-W-JOINT-A",
            d(2026, 1, 5),
            true,
            None,
            vec![("1000", 1_000_000), ("W-JOINT-A", -1_000_000)],
        ),
        j(
            13,
            1,
            "fund-W-JOINT-B",
            d(2026, 1, 5),
            true,
            None,
            vec![("1000", 1_000_000), ("W-JOINT-B", -1_000_000)],
        ),
    ];
    // wallet traffic: 120 alternating 1.0000 transfers keep W-ALICE net-zero and give G14 pages
    for k in 0..120i64 {
        let (a, b) = if k % 2 == 0 {
            ("W-ALICE", "1000")
        } else {
            ("1000", "W-ALICE")
        };
        v.push(J {
            id: 2000 + k,
            book: 1,
            r#ref: None,
            desc: "transfer".into(),
            date: d(2026, 1, 6) + Duration::days(k / 3),
            posted: true,
            reverses: None,
            lines: vec![(a, 10_000), (b, -10_000)],
        });
    }
    let debit = ["1000", "1100", "5000", "5100", "5101", "5102", "9000"];
    let credit = ["4000", "4100", "3000"];
    let mut rng = Lcg(seed ^ 0x1ed9e7);
    let mut id = 1000;
    for (y, m) in (2023..=2026).flat_map(|y| (1..=12).map(move |m| (y, m))) {
        if (y, m) > (2026, 2) {
            break;
        }
        for _ in 0..20 * scale {
            let date = d(y, m, 1 + rng.next(28) as u32);
            let mut e4 = (100 + rng.next(90_000) as i64) * 100;
            if rng.next(20) == 0 {
                e4 += 1 + rng.next(99) as i64; // 4-place amounts on 5%
            }
            let (a, b) = (debit[rng.next(7) as usize], credit[rng.next(3) as usize]);
            let r = if rng.next(10) < 6 {
                Some(format!("gen-{id}"))
            } else {
                None
            };
            v.push(J {
                id,
                book: 1,
                r#ref: r,
                desc: format!("generated {id}"),
                date,
                posted: true,
                reverses: None,
                lines: vec![(a, e4), (b, -e4)],
            });
            id += 1;
        }
    }
    v
}

/// Seed `url` (a `sqlite:` URL whose schema Loco's migrations already created).
pub async fn seed(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    seed_base(url, seed, scale).await
}

async fn seed_base(url: &str, seed: u64, scale: u32) -> Result<(), sqlx::Error> {
    let mut c = SqliteConnection::connect(url).await?;
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&mut c)
        .await?;
    let mut tx = c.begin().await?;
    for (code, name, minor) in CURRENCIES {
        sqlx::query("INSERT INTO currencies (code, name, minor_units) VALUES (?, ?, ?)")
            .bind(code)
            .bind(name)
            .bind(minor)
            .execute(&mut *tx)
            .await?;
    }
    for (id, slug, name, cur) in BOOKS {
        sqlx::query("INSERT INTO books (id, slug, name, base_currency, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(id).bind(slug).bind(name).bind(cur).bind(NOW).bind(NOW).execute(&mut *tx).await?;
    }
    let chart = chart();
    // periods: 48 months per book, closed through 2025-12
    for (book, _, _, _) in BOOKS {
        for i in 0..48i64 {
            let (y, m) = (2023 + (i / 12) as i32, 1 + (i % 12) as u32);
            let closed = y <= 2025;
            sqlx::query("INSERT INTO periods (id, book_id, starts_on, ends_on, status, closed_at) VALUES (?,?,?,?,?,?)")
                .bind((book - 1) * 100 + i + 1).bind(book).bind(d(y, m, 1).to_string()).bind(month_end(y, m).to_string())
                .bind(if closed { "closed" } else { "open" }).bind(if closed { Some(NOW) } else { None })
                .execute(&mut *tx).await?;
        }
    }
    let js = journals(seed, scale);
    let acct = |book: i64, code: &str| chart.iter().find(|a| a.1 == book && a.2 == code).unwrap();
    // balances and snapshots, computed in memory from the journals
    let mut bal: std::collections::BTreeMap<i64, (i64, i64)> = Default::default();
    let mut ledger: Vec<(i64, NaiveDate, i64)> = Vec::new(); // (account id, date, amount) posted only
    for j in js.iter().filter(|j| j.posted) {
        for (code, e4) in &j.lines {
            let a = acct(j.book, code);
            let e = bal.entry(a.0).or_default();
            e.0 += e4;
            e.1 += 1;
            ledger.push((a.0, j.date, *e4));
        }
    }
    for (id, book, code, name, kind, cur, parent, header, neg, group, closed) in
        chart.iter().cloned()
    {
        let (b, n) = bal.get(&id).copied().unwrap_or_default();
        sqlx::query("INSERT INTO accounts (id, book_id, code, name, kind, currency, parent_id, is_header, allow_negative, overdraft_group, balance, entries_count, lock_version, closed_at, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,0,?,?,?)")
            .bind(id).bind(book).bind(code).bind(name).bind(kind).bind(cur).bind(parent)
            .bind(header).bind(neg).bind(group).bind(amt(b)).bind(n).bind(closed).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    let mut entry_id = 0i64;
    for j in &js {
        let month = (j.date.year() - 2023) as i64 * 12 + j.date.month0() as i64;
        sqlx::query("INSERT INTO journals (id, book_id, period_id, external_ref, description, effective_date, status, posted_at, reverses_id, created_at) VALUES (?,?,?,?,?,?,?,?,?,?)")
            .bind(j.id).bind(j.book).bind((j.book - 1) * 100 + month + 1).bind(&j.r#ref).bind(&j.desc)
            .bind(j.date.to_string()).bind(if j.posted { "posted" } else { "pending" })
            .bind(if j.posted { Some(NOW) } else { None }).bind(j.reverses).bind(NOW)
            .execute(&mut *tx).await?;
        for (n, (code, e4)) in j.lines.iter().enumerate() {
            let a = acct(j.book, code);
            entry_id += 1;
            sqlx::query("INSERT INTO entries (id, journal_id, line_no, account_id, amount, currency, memo) VALUES (?,?,?,?,?,?,NULL)")
                .bind(entry_id).bind(j.id).bind(n as i64 + 1).bind(a.0).bind(amt(*e4)).bind(a.5)
                .execute(&mut *tx).await?;
        }
    }
    // holds H-1, H-2 on W-ALICE
    for (id, reference, amount, expires) in [
        (1, "H-1", "200.0000", "2026-03-02 12:00:00.000000"),
        (2, "H-2", "50.0000", "2026-03-01 11:00:00.000000"),
    ] {
        sqlx::query("INSERT INTO holds (id, reference, account_id, amount, status, expires_at, journal_id, created_at, updated_at) VALUES (?,?,20,?,'active',?,NULL,?,?)")
            .bind(id).bind(reference).bind(amount).bind(expires).bind(NOW).bind(NOW)
            .execute(&mut *tx).await?;
    }
    // snapshots: closed periods x non-header accounts with a posted entry on or before ends_on
    for (id, book, ..) in chart
        .iter()
        .filter(|a| !a.7)
        .map(|a| (a.0, a.1))
        .map(|(i, b)| (i, b, ()))
    {
        let _ = book;
        for (pi, end) in (0..36).map(|i| (i, month_end(2023 + i / 12, 1 + (i % 12) as u32))) {
            let _ = pi;
            let rows: Vec<_> = ledger.iter().filter(|l| l.0 == id && l.1 <= end).collect();
            if rows.is_empty() {
                continue;
            }
            let sum: i64 = rows.iter().map(|l| l.2).sum();
            sqlx::query("INSERT INTO balance_snapshots (account_id, as_of, balance, entries_count) VALUES (?,?,?,?)")
                .bind(id).bind(end.to_string()).bind(amt(sum)).bind(rows.len() as i64)
                .execute(&mut *tx).await?;
        }
    }
    // EUR->USD daily, weekends missing; 2026-02-27 is exactly 1.08250000
    let mut day = d(2023, 1, 1);
    let mut k = 0u64;
    while day <= d(2026, 3, 1) {
        if day.weekday().number_from_monday() <= 5 {
            let rate = if day == d(2026, 2, 27) {
                108_250_000
            } else {
                105_000_000 + (k * 37 % 1000) as i64 * 10_000 + (k % 7) as i64
            };
            sqlx::query(
                "INSERT INTO exchange_rates (base, quote, as_of, rate) VALUES ('EUR','USD',?,?)",
            )
            .bind(day.to_string())
            .bind(format!("{}.{:08}", rate / 100_000_000, rate % 100_000_000))
            .execute(&mut *tx)
            .await?;
        }
        k += 1;
        day += Duration::days(1);
    }
    tx.commit().await?;
    Ok(())
}
