//! Workload steps. Each returns the JSON `value` the SPEC defines (decimals as exact strings).

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::prelude::*;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::schema::{Account, Book, Entry, ExchangeRate, Hold, Journal, Period};

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("G01", |db| Box::pin(g01(db))),
    ("G02", |db| Box::pin(g02(db))),
    ("G03", |db| Box::pin(g03(db))),
    ("G04", |db| Box::pin(g04(db))),
    ("G05", |db| Box::pin(g05(db))),
    ("G06", |db| Box::pin(g06(db))),
    ("G07", |db| Box::pin(g07(db))),
    ("G08", |db| Box::pin(g08(db))),
    ("G09", |db| Box::pin(g09(db))),
    ("G10", |db| Box::pin(g10(db))),
    ("G11", |db| Box::pin(g11(db))),
    ("G12", |db| Box::pin(g12(db))),
    ("G13", |db| Box::pin(g13(db))),
    ("G14", |db| Box::pin(g14(db))),
    ("G15", |db| Box::pin(g15(db))),
];

fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

fn day(s: &str) -> Date {
    Date::parse_from_str(s, "%Y-%m-%d").unwrap()
}

/// A posted entry joined to its journal and account (loaded app-side, filters pushed down).
struct Line {
    id: i64,
    journal_id: i64,
    line_no: i16,
    date: Date,
    amount: Decimal,
    currency: String,
    account: Account,
}

async fn book_id(db: &Db, slug: &str) -> i64 {
    *Book::filter(Book::slug.eq(slug))
        .first(db)
        .await
        .unwrap()
        .unwrap()
        .id
        .get()
}

async fn accounts(db: &Db, book: i64) -> BTreeMap<i64, Account> {
    Account::filter(Account::book_id.eq(book))
        .all(db)
        .await
        .unwrap()
        .into_iter()
        .map(|a| (*a.id.get(), a))
        .collect()
}

/// Posted entries of `book` whose journal date is in `[from, to]` (either bound optional), in
/// total order (date, journal id, line_no).
async fn lines(db: &Db, book: i64, from: Option<&str>, to: Option<&str>) -> Vec<Line> {
    let accts = accounts(db, book).await;
    let mut js = Journal::filter(Journal::book_id.eq(book)).filter(Journal::status.eq("posted"));
    if let Some(f) = from {
        js = js.filter(Journal::effective_date.ge(day(f)));
    }
    if let Some(t) = to {
        js = js.filter(Journal::effective_date.le(day(t)));
    }
    let journals = js.all(db).await.unwrap();
    let dates: BTreeMap<i64, Date> = journals
        .iter()
        .map(|j| (*j.id.get(), j.effective_date))
        .collect();
    let ids: Vec<i64> = dates.keys().copied().collect();
    let mut out = Vec::new();
    for chunk in ids.chunks(400) {
        let es = Entry::filter(Entry::journal_id.in_list(chunk.to_vec()))
            .all(db)
            .await
            .unwrap();
        for e in es {
            out.push(Line {
                id: *e.id.get(),
                journal_id: e.journal_id,
                line_no: e.line_no,
                date: dates[&e.journal_id],
                amount: e.amount,
                currency: e.currency,
                account: accts[&e.account_id].clone(),
            });
        }
    }
    out.sort_by_key(|l| (l.date, l.journal_id, l.line_no));
    out
}

fn display(kind: &str, v: Decimal) -> Decimal {
    if kind == "asset" || kind == "expense" {
        v
    } else {
        -v
    }
}

/// G01 chart_of_accounts: depth-first pre-order, siblings by code, roots depth 0.
async fn g01(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let rows = Account::filter(Account::book_id.eq(book))
        .order_by(Account::code)
        .all(db)
        .await
        .unwrap();
    let mut out = Vec::new();
    fn walk(rows: &[Account], parent: Option<i64>, depth: u32, out: &mut Vec<Value>) {
        for a in rows.iter().filter(|a| a.parent_id == parent) {
            out.push(json!({"code": a.code, "name": a.name, "kind": a.kind, "depth": depth}));
            walk(rows, Some(*a.id.get()), depth + 1, out);
        }
    }
    walk(&rows, None, 0, &mut out);
    Value::Array(out)
}

/// G02 trial_balance as of 2026-02-28.
async fn g02(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let ls = lines(db, book, None, Some("2026-02-28")).await;
    let mut accts: BTreeMap<(String, String), (Decimal, Decimal)> = BTreeMap::new();
    let mut totals: BTreeMap<String, (Decimal, Decimal)> = BTreeMap::new();
    for l in &ls {
        let (dr, cr) = if l.amount.is_sign_positive() {
            (l.amount, Decimal::ZERO)
        } else {
            (Decimal::ZERO, -l.amount)
        };
        let a = accts
            .entry((l.account.code.clone(), l.currency.clone()))
            .or_default();
        a.0 += dr;
        a.1 += cr;
        let t = totals.entry(l.currency.clone()).or_default();
        t.0 += dr;
        t.1 += cr;
    }
    json!({
        "accounts": accts.iter().map(|((code, cur), (d, c))| json!({
            "code": code, "currency": cur, "debits": dec(*d, 4), "credits": dec(*c, 4), "net": dec(*d - *c, 4)
        })).collect::<Vec<_>>(),
        "totals": totals.iter().map(|(cur, (d, c))| json!({
            "currency": cur, "debits": dec(*d, 4), "credits": dec(*c, 4)
        })).collect::<Vec<_>>(),
    })
}

/// G03 account_statement for 1000, February 2026.
async fn g03(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let ls: Vec<Line> = lines(db, book, None, Some("2026-02-28"))
        .await
        .into_iter()
        .filter(|l| l.account.code == "1000")
        .collect();
    let feb = day("2026-02-01");
    let opening: Decimal = ls.iter().filter(|l| l.date < feb).map(|l| l.amount).sum();
    let mut running = opening;
    let mut rows = Vec::new();
    for l in ls.iter().filter(|l| l.date >= feb) {
        running += l.amount;
        rows.push(json!({
            "effective_date": l.date.to_string(), "journal_id": l.journal_id, "line_no": l.line_no,
            "amount": dec(l.amount, 4), "running": dec(running, 4)
        }));
    }
    json!({"opening": dec(opening, 4), "lines": rows, "closing": dec(running, 4)})
}

/// G04 balance_sheet as of 2025-12-31.
async fn g04(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let ls = lines(db, book, None, Some("2025-12-31")).await;
    let mut by: BTreeMap<String, Decimal> = BTreeMap::new();
    for kind in ["asset", "liability", "equity"] {
        by.insert(kind.to_owned(), Decimal::ZERO);
    }
    for l in &ls {
        if let Some(t) = by.get_mut(&l.account.kind) {
            *t += display(&l.account.kind, l.amount);
        }
    }
    Value::Array(
        by.iter()
            .map(|(k, t)| json!({"kind": k, "total": dec(*t, 4)}))
            .collect(),
    )
}

/// G05 income_statement_2025.
async fn g05(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let ls = lines(db, book, Some("2025-01-01"), Some("2025-12-31")).await;
    let mut by: BTreeMap<String, (String, Decimal)> = BTreeMap::new();
    for l in ls
        .iter()
        .filter(|l| l.account.kind == "revenue" || l.account.kind == "expense")
    {
        let e = by
            .entry(l.account.code.clone())
            .or_insert_with(|| (l.account.kind.clone(), Decimal::ZERO));
        e.1 += display(&l.account.kind, l.amount);
    }
    let mut net = Decimal::ZERO;
    for (kind, v) in by.values() {
        if kind == "revenue" {
            net += *v
        } else {
            net -= *v
        }
    }
    json!({
        "lines": by.iter().map(|(c, (k, v))| json!({"code": c, "kind": k, "amount": dec(*v, 4)})).collect::<Vec<_>>(),
        "net_income": dec(net, 4),
    })
}

/// G06 journal_detail of anchor-j-fx.
async fn g06(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let j = Journal::filter(Journal::book_id.eq(book))
        .filter(Journal::external_ref.eq("anchor-j-fx"))
        .first(db)
        .await
        .unwrap()
        .unwrap();
    let accts = accounts(db, book).await;
    let es = Entry::filter(Entry::journal_id.eq(*j.id.get()))
        .order_by(Entry::line_no)
        .all(db)
        .await
        .unwrap();
    json!({
        "external_ref": j.external_ref, "effective_date": j.effective_date.to_string(),
        "status": j.status, "posted_at": j.posted_at.map(ts),
        "entries": es.iter().map(|e| json!({
            "line_no": e.line_no, "code": accts[&e.account_id].code,
            "currency": e.currency, "amount": dec(e.amount, 4)
        })).collect::<Vec<_>>(),
    })
}

/// G07 unbalanced_journals (app-side grouping; the group/having path is a later slice).
async fn g07(db: &Db) -> Value {
    let es = Entry::all(db).await.unwrap();
    let mut sums: BTreeMap<(i64, String), Decimal> = BTreeMap::new();
    for e in es {
        *sums.entry((e.journal_id, e.currency)).or_default() += e.amount;
    }
    let mut ids: Vec<i64> = sums
        .iter()
        .filter(|(_, v)| !v.is_zero())
        .map(|((j, _), _)| *j)
        .collect();
    ids.dedup();
    json!(ids)
}

async fn active_holds(db: &Db, account: i64) -> Vec<Hold> {
    Hold::filter(Hold::account_id.eq(account))
        .filter(Hold::status.eq("active"))
        .all(db)
        .await
        .unwrap()
}

/// G08 available_balance.
async fn g08(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let accts = accounts(db, book).await;
    let mut out = Vec::new();
    for code in ["W-ALICE", "W-BOB"] {
        let a = accts.values().find(|a| a.code == code).unwrap();
        let disp = display(&a.kind, a.balance);
        let holds: Decimal = active_holds(db, *a.id.get())
            .await
            .iter()
            .map(|h| h.amount)
            .sum();
        out.push(json!({"code": code, "display": dec(disp, 4), "holds": dec(holds, 4), "available": dec(disp - holds, 4)}));
    }
    Value::Array(out)
}

/// G09 fx_revaluation as of 2026-02-28.
async fn g09(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let asof = day("2026-02-28");
    let ls = lines(db, book, None, Some("2026-02-28")).await;
    let accts = accounts(db, book).await;
    let mut list: Vec<&Account> = accts
        .values()
        .filter(|a| !a.is_header && a.currency != "USD")
        .collect();
    list.sort_by(|a, b| a.code.cmp(&b.code));
    let mut out = Vec::new();
    for a in list {
        let bal: Decimal = ls
            .iter()
            .filter(|l| l.account.id.get() == a.id.get())
            .map(|l| l.amount)
            .sum();
        let disp = display(&a.kind, bal);
        let r = ExchangeRate::filter(ExchangeRate::base.eq(a.currency.as_str()))
            .filter(ExchangeRate::quote.eq("USD"))
            .filter(ExchangeRate::as_of.le(asof))
            .order_by(ExchangeRate::as_of.desc())
            .first(db)
            .await
            .unwrap()
            .unwrap();
        out.push(json!({
            "code": a.code, "currency": a.currency, "display": dec(disp, 4),
            "rate": dec(r.rate, 8), "rate_as_of": r.as_of.to_string(), "usd": dec(disp * r.rate, 2)
        }));
    }
    Value::Array(out)
}

/// G10 largest_journals_2025.
async fn g10(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let ls = lines(db, book, Some("2025-01-01"), Some("2025-12-31")).await;
    let mut by: BTreeMap<i64, Decimal> = BTreeMap::new();
    for l in ls.iter().filter(|l| l.amount.is_sign_positive()) {
        *by.entry(l.journal_id).or_default() += l.amount;
    }
    let mut v: Vec<(i64, Decimal)> = by.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Value::Array(
        v.into_iter()
            .take(10)
            .map(|(id, t)| json!({"id": id, "total_debit": dec(t, 4)}))
            .collect(),
    )
}

/// G11 periods_of_book (2026).
async fn g11(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let ps = Period::filter(Period::book_id.eq(book))
        .filter(Period::starts_on.ge(day("2026-01-01")))
        .filter(Period::starts_on.le(day("2026-12-31")))
        .order_by(Period::starts_on)
        .all(db)
        .await
        .unwrap();
    Value::Array(ps.iter().map(|p| json!({"starts_on": p.starts_on.to_string(), "ends_on": p.ends_on.to_string(), "status": p.status})).collect())
}

/// G12 monthly_activity_2025 (application-side month bucketing).
async fn g12(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let ls = lines(db, book, Some("2025-01-01"), Some("2025-12-31")).await;
    let mut m: BTreeMap<String, (std::collections::BTreeSet<i64>, Decimal)> = BTreeMap::new();
    for i in 1..=12 {
        m.insert(format!("2025-{i:02}"), Default::default());
    }
    for l in &ls {
        let e = m.get_mut(&l.date.format("%Y-%m").to_string()).unwrap();
        e.0.insert(l.journal_id);
        if l.amount.is_sign_positive() {
            e.1 += l.amount;
        }
    }
    Value::Array(
        m.iter()
            .map(|(k, (j, d))| json!({"month": k, "journals": j.len(), "debits": dec(*d, 4)}))
            .collect(),
    )
}

/// G13 snapshot_drift.
async fn g13(db: &Db) -> Value {
    use crate::schema::BalanceSnapshot;
    let book = book_id(db, "acme-us").await;
    let accts = accounts(db, book).await;
    let ls = lines(db, book, None, None).await;
    let mut snaps = BalanceSnapshot::all(db).await.unwrap();
    snaps.sort_by_key(|s| (accts.get(&s.account_id).map(|a| a.code.clone()), s.as_of));
    let mut out = Vec::new();
    for s in snaps {
        let Some(a) = accts.get(&s.account_id) else {
            continue;
        };
        let live: Decimal = ls
            .iter()
            .filter(|l| l.account.id.get() == a.id.get() && l.date <= s.as_of)
            .map(|l| l.amount)
            .sum();
        if live != s.balance {
            out.push(json!({"code": a.code, "as_of": s.as_of.to_string()}));
        }
    }
    Value::Array(out)
}

/// G14 keyset_vs_offset on W-ALICE, page 3 of 50.
async fn g14(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let mut ls: Vec<Line> = lines(db, book, None, None)
        .await
        .into_iter()
        .filter(|l| l.account.code == "W-ALICE")
        .collect();
    ls.sort_by(|a, b| (b.date, b.id).cmp(&(a.date, a.id)));
    let page = |from: usize| ls.iter().skip(from).take(50).collect::<Vec<_>>();
    let keyset: Vec<&Line> = match page(50).last() {
        Some(last) => ls
            .iter()
            .filter(|l| (l.date, l.id) < (last.date, last.id))
            .take(50)
            .collect(),
        None => Vec::new(),
    };
    let offset = page(100);
    let equal = keyset.iter().map(|l| l.id).eq(offset.iter().map(|l| l.id));
    json!({
        "rows": keyset.iter().map(|l| json!({"id": l.id, "effective_date": l.date.to_string(), "amount": dec(l.amount, 4)})).collect::<Vec<_>>(),
        "equal": equal,
    })
}

/// G15 hold_list for W-ALICE.
async fn g15(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let accts = accounts(db, book).await;
    let a = accts.values().find(|a| a.code == "W-ALICE").unwrap();
    let mut hs = active_holds(db, *a.id.get()).await;
    hs.sort_by(|a, b| (a.expires_at, &a.reference).cmp(&(b.expires_at, &b.reference)));
    Value::Array(hs.iter().map(|h| json!({"reference": h.reference, "amount": dec(h.amount, 4), "expires_at": ts(h.expires_at)})).collect())
}
