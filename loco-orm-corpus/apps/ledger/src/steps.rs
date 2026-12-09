//! Workload steps. Each returns the JSON `value` the SPEC defines (decimals as exact strings).

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::{count_distinct, sum, Window};
use loco_orm::prelude::*;
use rust_decimal::RoundingStrategy;
use serde_json::{json, Value};

use crate::posting::{self, PostError};
use crate::schema::{Account, BalanceSnapshot, Book, Entry, ExchangeRate, Hold, Journal, Period};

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
    ("G16", |db| Box::pin(g16(db))),
    ("G17", |db| Box::pin(g17(db))),
    ("G18", |db| Box::pin(g18(db))),
    ("G19", |db| Box::pin(g19(db))),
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

/// Posted entries of one book joined to their journal and account (typed joins).
macro_rules! posted {
    ($book:expr) => {
        Entry::query()
            .join_on::<Journal, _, _>(Entry::journal_id.eq(Journal::id.raw()))
            .join_on::<Account, _, _>(Entry::account_id.eq(Account::id.raw()))
            .filter(Journal::book_id.eq($book) & Journal::status.eq("posted"))
    };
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

fn z(v: Option<Decimal>) -> Decimal {
    v.unwrap_or(Decimal::ZERO)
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

/// G02 trial_balance as of 2026-02-28: grouped conditional sums.
async fn g02(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let asof = day("2026-02-28");
    let rows = posted!(book)
        .filter(Journal::effective_date.le(asof))
        .group_by((Account::code, Entry::currency))
        .select((
            Account::code,
            Entry::currency,
            sum(Entry::amount).filter(Entry::amount.gt(Decimal::ZERO)),
            sum(Entry::amount).filter(Entry::amount.lt(Decimal::ZERO)),
        ))
        .order_by(Account::code)
        .all(db)
        .await
        .unwrap();
    let totals = posted!(book)
        .filter(Journal::effective_date.le(asof))
        .group_by(Entry::currency)
        .select((
            Entry::currency,
            sum(Entry::amount).filter(Entry::amount.gt(Decimal::ZERO)),
            sum(Entry::amount).filter(Entry::amount.lt(Decimal::ZERO)),
        ))
        .order_by(Entry::currency)
        .all(db)
        .await
        .unwrap();
    json!({
        "accounts": rows.iter().map(|(code, cur, d, c)| {
            let (d, c) = (z(*d), Decimal::ZERO - z(*c));
            json!({"code": code, "currency": cur, "debits": dec(d, 4), "credits": dec(c, 4), "net": dec(d - c, 4)})
        }).collect::<Vec<_>>(),
        "totals": totals.iter().map(|(cur, d, c)| json!({
            "currency": cur, "debits": dec(z(*d), 4), "credits": dec(Decimal::ZERO - z(*c), 4)
        })).collect::<Vec<_>>(),
    })
}

/// G03 account_statement for 1000, February 2026: opening by `SUM`, running by a window sum.
async fn g03(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let (feb, end) = (day("2026-02-01"), day("2026-02-28"));
    let opening = z(posted!(book)
        .filter(Account::code.eq("1000") & Journal::effective_date.lt(feb))
        .sum(Entry::amount, db)
        .await
        .unwrap());
    let rows = posted!(book)
        .filter(
            Account::code.eq("1000")
                & Journal::effective_date.ge(feb)
                & Journal::effective_date.le(end),
        )
        .select((
            Journal::effective_date,
            Entry::journal_id,
            Entry::line_no,
            Entry::amount,
            sum(Entry::amount).over(Window::new().order_by((
                Journal::effective_date,
                Entry::journal_id,
                Entry::line_no,
            ))),
        ))
        .order_by((Journal::effective_date, Entry::journal_id, Entry::line_no))
        .all(db)
        .await
        .unwrap();
    let mut closing = opening;
    let lines: Vec<Value> = rows
        .iter()
        .map(|(date, jid, line, amount, cum)| {
            closing = opening + z(*cum);
            json!({"effective_date": date.to_string(), "journal_id": jid, "line_no": line,
                   "amount": dec(*amount, 4), "running": dec(closing, 4)})
        })
        .collect();
    json!({"opening": dec(opening, 4), "lines": lines, "closing": dec(closing, 4)})
}

/// G04 balance_sheet as of 2025-12-31: display balance per kind from grouped sums.
async fn g04(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let rows = posted!(book)
        .filter(Journal::effective_date.le(day("2025-12-31")))
        .filter(Account::kind.in_list(vec!["asset", "liability", "equity"]))
        .group_by(Account::kind)
        .select((Account::kind, sum(Entry::amount)))
        .order_by(Account::kind)
        .all(db)
        .await
        .unwrap();
    let mut by: BTreeMap<String, Decimal> = ["asset", "equity", "liability"]
        .iter()
        .map(|k| ((*k).to_owned(), Decimal::ZERO))
        .collect();
    for (kind, total) in rows {
        by.insert(kind.clone(), display(&kind, z(total)));
    }
    Value::Array(
        by.iter()
            .map(|(k, t)| json!({"kind": k, "total": dec(*t, 4)}))
            .collect(),
    )
}

/// G05 income_statement_2025: grouped sums over revenue and expense accounts.
async fn g05(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let rows = posted!(book)
        .filter(
            Journal::effective_date.ge(day("2025-01-01"))
                & Journal::effective_date.le(day("2025-12-31")),
        )
        .filter(Account::kind.in_list(vec!["revenue", "expense"]))
        .group_by((Account::code, Account::kind))
        .select((Account::code, Account::kind, sum(Entry::amount)))
        .order_by(Account::code)
        .all(db)
        .await
        .unwrap();
    let mut net = Decimal::ZERO;
    let mut lines = Vec::new();
    for (code, kind, total) in rows {
        let v = display(&kind, z(total));
        if kind == "revenue" {
            net += v
        } else {
            net -= v
        }
        lines.push(json!({"code": code, "kind": kind, "amount": dec(v, 4)}));
    }
    json!({"lines": lines, "net_income": dec(net, 4)})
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

/// G07 unbalanced_journals: `GROUP BY journal, currency HAVING SUM(amount) <> 0`.
async fn g07(db: &Db) -> Value {
    let rows = Entry::query()
        .group_by((Entry::journal_id, Entry::currency))
        .having(sum(Entry::amount).ne(Decimal::ZERO))
        .select(Entry::journal_id)
        .order_by(Entry::journal_id)
        .all(db)
        .await
        .unwrap();
    let mut ids = rows;
    ids.dedup();
    json!(ids)
}

async fn holds_sum(db: &Db, account: i64) -> Decimal {
    z(Hold::filter(Hold::account_id.eq(account))
        .filter(Hold::status.eq("active"))
        .sum(Hold::amount, db)
        .await
        .unwrap())
}

/// G08 available_balance.
async fn g08(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let accts = accounts(db, book).await;
    let mut out = Vec::new();
    for code in ["W-ALICE", "W-BOB"] {
        let a = accts.values().find(|a| a.code == code).unwrap();
        let disp = display(&a.kind, a.balance);
        let holds = holds_sum(db, *a.id.get()).await;
        out.push(json!({"code": code, "display": dec(disp, 4), "holds": dec(holds, 4), "available": dec(disp - holds, 4)}));
    }
    Value::Array(out)
}

/// G09 fx_revaluation as of 2026-02-28.
async fn g09(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let asof = day("2026-02-28");
    let accts = accounts(db, book).await;
    let mut list: Vec<&Account> = accts
        .values()
        .filter(|a| !a.is_header && a.currency != "USD")
        .collect();
    list.sort_by(|a, b| a.code.cmp(&b.code));
    let mut out = Vec::new();
    for a in list {
        let bal = z(posted!(book)
            .filter(Account::code.eq(a.code.as_str()) & Journal::effective_date.le(asof))
            .sum(Entry::amount, db)
            .await
            .unwrap());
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

/// G10 largest_journals_2025: grouped conditional sum, ordered by the aggregate.
async fn g10(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let total = || sum(Entry::amount).filter(Entry::amount.gt(Decimal::ZERO));
    let rows = posted!(book)
        .filter(
            Journal::effective_date.ge(day("2025-01-01"))
                & Journal::effective_date.le(day("2025-12-31")),
        )
        .group_by(Journal::id)
        .select((Journal::id, total()))
        .order_by((total().desc(), Journal::id))
        .limit(10)
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.into_iter()
            .take(10)
            .map(|(id, t)| json!({"id": *id.get(), "total_debit": dec(z(t), 4)}))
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

/// G12 monthly_activity_2025: grouped per day by the database, bucketed by month in the app
/// (the SPEC allows application-side month truncation).
async fn g12(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let rows = posted!(book)
        .filter(
            Journal::effective_date.ge(day("2025-01-01"))
                & Journal::effective_date.le(day("2025-12-31")),
        )
        .group_by(Journal::effective_date)
        .select((
            Journal::effective_date,
            count_distinct(Journal::id),
            sum(Entry::amount).filter(Entry::amount.gt(Decimal::ZERO)),
        ))
        .all(db)
        .await
        .unwrap();
    let mut m: BTreeMap<String, (i64, Decimal)> = (1..=12)
        .map(|i| (format!("2025-{i:02}"), (0, Decimal::ZERO)))
        .collect();
    for (date, n, debits) in rows {
        let e = m.get_mut(&date.format("%Y-%m").to_string()).unwrap();
        e.0 += n;
        e.1 += z(debits);
    }
    Value::Array(
        m.iter()
            .map(|(k, (j, d))| json!({"month": k, "journals": j, "debits": dec(*d, 4)}))
            .collect(),
    )
}

/// G13 snapshot_drift: snapshots joined to the entries up to `as_of`, `HAVING SUM <> balance`.
async fn g13(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let rows = BalanceSnapshot::query()
        .join_on::<Account, _, _>(
            Account::id.raw().eq(BalanceSnapshot::account_id) & Account::book_id.eq(book),
        )
        .join_on::<Entry, _, _>(Entry::account_id.eq(Account::id.raw()))
        .join_on::<Journal, _, _>(
            Journal::id.raw().eq(Entry::journal_id)
                & Journal::status.eq("posted")
                & Journal::effective_date.le(BalanceSnapshot::as_of),
        )
        .group_by((
            Account::code,
            BalanceSnapshot::as_of,
            BalanceSnapshot::balance,
        ))
        .having(sum(Entry::amount).ne(BalanceSnapshot::balance))
        .select((Account::code, BalanceSnapshot::as_of))
        .order_by((Account::code, BalanceSnapshot::as_of))
        .all(db)
        .await
        .unwrap();
    Value::Array(
        rows.iter()
            .map(|(code, as_of)| json!({"code": code, "as_of": as_of.to_string()}))
            .collect(),
    )
}

/// G14 keyset_vs_offset on W-ALICE, page 3 of 50.
async fn g14(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let page = |offset: u64| {
        posted!(book)
            .filter(Account::code.eq("W-ALICE"))
            .select((Entry::id, Journal::effective_date, Entry::amount))
            .order_by((Journal::effective_date.desc(), Entry::id.desc()))
            .limit(50)
            .offset(offset)
    };
    let page2 = page(50).all(db).await.unwrap();
    let keyset = match page2.last() {
        Some((last_id, last_date, _)) => posted!(book)
            .filter(Account::code.eq("W-ALICE"))
            .filter(
                Journal::effective_date.lt(*last_date)
                    | (Journal::effective_date.eq(*last_date) & Entry::id.lt(last_id.clone())),
            )
            .select((Entry::id, Journal::effective_date, Entry::amount))
            .order_by((Journal::effective_date.desc(), Entry::id.desc()))
            .limit(50)
            .all(db)
            .await
            .unwrap(),
        None => Vec::new(),
    };
    let offset = page(100).all(db).await.unwrap();
    let equal = keyset
        .iter()
        .map(|r| r.0.clone())
        .eq(offset.iter().map(|r| r.0.clone()));
    json!({
        "rows": keyset.iter().map(|(id, d, a)| json!({"id": *id.get(), "effective_date": d.to_string(), "amount": dec(*a, 4)})).collect::<Vec<_>>(),
        "equal": equal,
    })
}

/// G15 hold_list for W-ALICE.
async fn g15(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let accts = accounts(db, book).await;
    let a = accts.values().find(|a| a.code == "W-ALICE").unwrap();
    let hs = Hold::filter(Hold::account_id.eq(*a.id.get()))
        .filter(Hold::status.eq("active"))
        .order_by((Hold::expires_at, Hold::reference))
        .all(db)
        .await
        .unwrap();
    Value::Array(hs.iter().map(|h| json!({"reference": h.reference, "amount": dec(h.amount, 4), "expires_at": ts(h.expires_at)})).collect())
}

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

/// One posting in its own transaction; a validation error rolls it back and becomes the
/// step's `{"error": ..}` value.
async fn post_tx(
    db: &Db,
    book: i64,
    ext_ref: Option<&str>,
    date: &str,
    legs: &[(&str, Decimal)],
) -> Result<posting::Posted, PostError> {
    db.transaction(async |tx| posting::post(tx, book, ext_ref, day(date), "step", legs, None).await)
        .await
}

fn post_error(e: PostError) -> Value {
    match e {
        PostError::Validation(r) => json!({"error": format!("validation:{r}")}),
        PostError::Db(e) if e.is_unique_violation() => json!({"error": "unique_violation"}),
        PostError::Db(e) => panic!("{e}"),
    }
}

async fn balances(db: &Db, book: i64, codes: &[&str], counts: bool) -> Value {
    let by_code: BTreeMap<String, Account> = accounts(db, book)
        .await
        .into_values()
        .map(|a| (a.code.clone(), a))
        .collect();
    Value::Array(
        codes
            .iter()
            .map(|c| {
                let a = &by_code[*c];
                if counts {
                    json!({"code": c, "balance": dec(a.balance, 4), "entries_count": a.entries_count})
                } else {
                    json!({"code": c, "balance": dec(a.balance, 4)})
                }
            })
            .collect(),
    )
}

/// G16 post_simple.
async fn g16(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let legs = [("1000", d("125.5000")), ("4000", d("-125.5000"))];
    match post_tx(db, book, Some("step-g16"), "2026-03-01", &legs).await {
        Ok(p) => {
            let j = Journal::find(p.journal_id, db).await.unwrap();
            json!({"status": j.status, "posted_at": ts(j.posted_at.unwrap()),
                   "balances": balances(db, book, &["1000", "4000"], true).await})
        }
        Err(e) => post_error(e),
    }
}

/// G17 post_unbalanced.
async fn g17(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let legs = [("1000", d("100.00")), ("4000", d("-99.99"))];
    match post_tx(db, book, Some("step-g17"), "2026-03-01", &legs).await {
        Ok(_) => json!("posted"),
        Err(e) => post_error(e),
    }
}

/// G18 post_into_closed_period.
async fn g18(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let legs = [("1000", d("10.00")), ("4000", d("-10.00"))];
    match post_tx(db, book, Some("step-g18"), "2025-12-15", &legs).await {
        Ok(_) => json!("posted"),
        Err(e) => post_error(e),
    }
}

/// G19 post_idempotent_existing_ref.
async fn g19(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let legs = [("1000", d("7.00")), ("4000", d("-7.00"))];
    match post_tx(db, book, Some("anchor-j-1"), "2026-03-01", &legs).await {
        Ok(p) => json!({"created": p.created, "journal_id": p.journal_id}),
        Err(e) => post_error(e),
    }
}
