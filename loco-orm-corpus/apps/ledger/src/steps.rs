//! Workload steps. Each returns the JSON `value` the SPEC defines (decimals as exact strings).

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use loco_orm::expr::{count_distinct, round, sum, Window};
use loco_orm::prelude::*;
use loco_orm::{InTransaction, Primary};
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
    ("G20", |db| Box::pin(g20(db))),
    ("G21", |db| Box::pin(g21(db))),
    ("G22", |db| Box::pin(g22(db))),
    ("G23", |db| Box::pin(g23(db))),
    ("G24", |db| Box::pin(g24(db))),
    ("G25", |db| Box::pin(g25(db))),
    ("G26", |db| Box::pin(g26(db))),
    ("G27", |db| Box::pin(g27(db))),
    ("G28", |db| Box::pin(g28(db))),
    ("G29", |db| Box::pin(g29(db))),
    ("G30", |db| Box::pin(g30(db))),
    ("G31", |db| Box::pin(g31(db))),
    ("G32", |db| Box::pin(g32(db))),
    ("G33", |db| Box::pin(g33(db))),
    ("G34", |db| Box::pin(g34(db))),
    ("G35", |db| Box::pin(g35(db))),
    ("G36", |db| Box::pin(g36(db))),
];

pub(crate) fn dec(d: Decimal, scale: u32) -> String {
    format!(
        "{:.*}",
        scale as usize,
        d.round_dp_with_strategy(scale, RoundingStrategy::MidpointAwayFromZero)
    )
}

fn ts(t: Timestamp) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

pub(crate) fn day(s: &str) -> Date {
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

pub(crate) async fn book_id(_db: &Db, slug: &str) -> i64 {
    *Book::filter(Book::slug.eq(slug))
        .first()
        .await
        .unwrap()
        .unwrap()
        .id
        .get()
}

async fn accounts(_db: &Db, book: i64) -> BTreeMap<i64, Account> {
    Account::filter(Account::book_id.eq(book))
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|a| (*a.id.get(), a))
        .collect()
}

fn z(v: Option<Decimal>) -> Decimal {
    v.unwrap_or(Decimal::ZERO)
}

pub(crate) fn display(kind: &str, v: Decimal) -> Decimal {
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
        .order(Account::code)
        .all()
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
        .group((Account::code, Entry::currency))
        .select((
            Account::code,
            Entry::currency,
            sum(Entry::amount).filter(Entry::amount.gt(Decimal::ZERO)),
            sum(Entry::amount).filter(Entry::amount.lt(Decimal::ZERO)),
        ))
        .order(Account::code)
        .all()
        .await
        .unwrap();
    let totals = posted!(book)
        .filter(Journal::effective_date.le(asof))
        .group(Entry::currency)
        .select((
            Entry::currency,
            sum(Entry::amount).filter(Entry::amount.gt(Decimal::ZERO)),
            sum(Entry::amount).filter(Entry::amount.lt(Decimal::ZERO)),
        ))
        .order(Entry::currency)
        .all()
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
        .sum(Entry::amount)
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
            sum(Entry::amount).over(Window::new().order((
                Journal::effective_date,
                Entry::journal_id,
                Entry::line_no,
            ))),
        ))
        .order((Journal::effective_date, Entry::journal_id, Entry::line_no))
        .all()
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
        .group(Account::kind)
        .select((Account::kind, sum(Entry::amount)))
        .order(Account::kind)
        .all()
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
        .group((Account::code, Account::kind))
        .select((Account::code, Account::kind, sum(Entry::amount)))
        .order(Account::code)
        .all()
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
        .first()
        .await
        .unwrap()
        .unwrap();
    let accts = accounts(db, book).await;
    let es = Entry::filter(Entry::journal_id.eq(*j.id.get()))
        .order(Entry::line_no)
        .all()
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
async fn g07(_db: &Db) -> Value {
    let rows = Entry::query()
        .group((Entry::journal_id, Entry::currency))
        .having(sum(Entry::amount).ne(Decimal::ZERO))
        .select(Entry::journal_id)
        .order(Entry::journal_id)
        .all()
        .await
        .unwrap();
    let mut ids = rows;
    ids.dedup();
    json!(ids)
}

async fn holds_sum(_db: &Db, account: i64) -> Decimal {
    z(Hold::filter(Hold::account_id.eq(account))
        .filter(Hold::status.eq("active"))
        .sum(Hold::amount)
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
            .sum(Entry::amount)
            .await
            .unwrap());
        let disp = display(&a.kind, bal);
        let r = ExchangeRate::filter(ExchangeRate::base.eq(a.currency.as_str()))
            .filter(ExchangeRate::quote.eq("USD"))
            .filter(ExchangeRate::as_of.le(asof))
            .order(ExchangeRate::as_of.desc())
            .first()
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
        .group(Journal::id)
        .select((Journal::id, total()))
        .order((total().desc(), Journal::id))
        .limit(10)
        .all()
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
        .order(Period::starts_on)
        .all()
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
        .group(Journal::effective_date)
        .select((
            Journal::effective_date,
            count_distinct(Journal::id),
            sum(Entry::amount).filter(Entry::amount.gt(Decimal::ZERO)),
        ))
        .all()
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
        .group((
            Account::code,
            BalanceSnapshot::as_of,
            BalanceSnapshot::balance,
        ))
        .having(round(sum(Entry::amount), 4).ne(BalanceSnapshot::balance))
        .select((Account::code, BalanceSnapshot::as_of))
        .order((Account::code, BalanceSnapshot::as_of))
        .all()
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
            .order((Journal::effective_date.desc(), Entry::id.desc()))
            .limit(50)
            .offset(offset)
    };
    let page2 = page(50).all().await.unwrap();
    let keyset = match page2.last() {
        Some((last_id, last_date, _)) => posted!(book)
            .filter(Account::code.eq("W-ALICE"))
            .filter(
                Journal::effective_date.lt(*last_date)
                    | (Journal::effective_date.eq(*last_date) & Entry::id.lt(*last_id)),
            )
            .select((Entry::id, Journal::effective_date, Entry::amount))
            .order((Journal::effective_date.desc(), Entry::id.desc()))
            .limit(50)
            .all()
            .await
            .unwrap(),
        None => Vec::new(),
    };
    let offset = page(100).all().await.unwrap();
    let equal = keyset.iter().map(|r| r.0).eq(offset.iter().map(|r| r.0));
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
        .order((Hold::expires_at, Hold::reference))
        .all()
        .await
        .unwrap();
    Value::Array(hs.iter().map(|h| json!({"reference": h.reference, "amount": dec(h.amount, 4), "expires_at": ts(h.expires_at)})).collect())
}

pub(crate) fn d(s: &str) -> Decimal {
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

pub(crate) fn post_error(e: PostError) -> Value {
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
            let j = Journal::find(p.journal_id).await.unwrap();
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

/// G20 post_multi_currency.
async fn g20(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let legs = [
        ("1200", d("50.0000")),
        ("2901", d("-50.0000")),
        ("2900", d("54.1200")),
        ("1000", d("-54.1200")),
    ];
    match post_tx(db, book, Some("step-g20"), "2026-03-01", &legs).await {
        Ok(p) => {
            json!({"entries": Entry::filter(Entry::journal_id.eq(p.journal_id)).count().await.unwrap(),
                        "balances": balances(db, book, &["1000", "1200", "2900", "2901"], false).await})
        }
        Err(e) => post_error(e),
    }
}

/// G21 post_zero_decimal_currency.
async fn g21(db: &Db) -> Value {
    let book = book_id(db, "acme-jp").await;
    let a = post_tx(
        db,
        book,
        None,
        "2026-03-01",
        &[("1000", d("1500")), ("4000", d("-1500"))],
    )
    .await;
    if let Err(e) = a {
        return post_error(e);
    }
    let bal = balances(db, book, &["1000"], false).await;
    let b = match post_tx(
        db,
        book,
        None,
        "2026-03-01",
        &[("1000", d("10.5")), ("4000", d("-10.5"))],
    )
    .await
    {
        Ok(_) => json!("posted"),
        Err(e) => post_error(e),
    };
    json!({"a": {"balance_1000": bal[0]["balance"]}, "b": b})
}

/// G22 allocate_with_remainder: 100.00 over 5100..5102, remainder one minor unit at a time.
async fn g22(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let total = d("100.00");
    let codes = ["5100", "5101", "5102"];
    let share = (total / Decimal::from(3)).round_dp_with_strategy(2, RoundingStrategy::ToZero);
    let mut rest = total - share * Decimal::from(3);
    let cent = d("0.01");
    let mut amounts = Vec::new();
    for _ in codes {
        let extra = if rest > Decimal::ZERO {
            cent
        } else {
            Decimal::ZERO
        };
        rest -= extra;
        amounts.push(share + extra);
    }
    let mut legs: Vec<(&str, Decimal)> = vec![("1000", -total)];
    legs.extend(codes.iter().copied().zip(amounts.iter().copied()));
    match post_tx(db, book, Some("step-g22"), "2026-03-01", &legs).await {
        Ok(_) => json!({"allocations": codes.iter().zip(&amounts)
                            .map(|(c, a)| json!({"code": c, "amount": dec(*a, 2)})).collect::<Vec<_>>(),
                        "credit_1000": dec(total, 2)}),
        Err(e) => post_error(e),
    }
}

/// Reverse the journal `reference` (mirrored legs, same line_no) dated TODAY.
async fn reverse(db: &Db, book: i64, reference: &str) -> Result<(String, i64), PostError> {
    let by_id: BTreeMap<i64, Account> = accounts(db, book).await;
    let orig = Journal::filter(Journal::book_id.eq(book) & Journal::external_ref.eq(reference))
        .first()
        .await?
        .unwrap();
    let entries = Entry::filter(Entry::journal_id.eq(*orig.id.get()))
        .order(Entry::line_no)
        .all()
        .await?;
    let legs: Vec<(&str, Decimal)> = entries
        .iter()
        .map(|e| (by_id[&e.account_id].code.as_str(), -e.amount))
        .collect();
    let rref = format!("rev:{reference}");
    let oid = *orig.id.get();
    let p = db
        .transaction(async |tx| {
            posting::post(
                tx,
                book,
                Some(&rref),
                day("2026-03-01"),
                "reversal",
                &legs,
                Some(oid),
            )
            .await
        })
        .await?;
    Ok((rref, p.journal_id))
}

/// G23 reverse_journal.
async fn g23(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    match reverse(db, book, "anchor-j-2").await {
        Ok((_, jid)) => {
            let by_id = accounts(db, book).await;
            let es = Entry::filter(Entry::journal_id.eq(jid))
                .order(Entry::line_no)
                .all()
                .await
                .unwrap();
            json!({"reverses_ref": "anchor-j-2",
                   "entries": es.iter().map(|e| json!({"line_no": e.line_no,
                        "code": by_id[&e.account_id].code, "amount": dec(e.amount, 4)})).collect::<Vec<_>>(),
                   "balances": balances(db, book, &["1000", "5000"], false).await})
        }
        Err(e) => post_error(e),
    }
}

/// G24 reverse_twice: the unique index on `reverses_id` is the guard.
async fn g24(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    match reverse(db, book, "anchor-j-3").await {
        Ok(_) => json!("reversed"),
        Err(e) => post_error(e),
    }
}

/// Close the period starting `starts`: no pending journals, one snapshot per non-header
/// account with posted entries up to the period end, then `closed`. One transaction.
async fn close_period(db: &Db, book: i64, starts: &str) -> Result<i64, PostError> {
    db.transaction(async |_tx| {
        let period = Period::filter(Period::book_id.eq(book) & Period::starts_on.eq(day(starts)))
            .first()
            .await?
            .unwrap();
        let pending = Journal::filter(
            Journal::period_id.eq(*period.id.get()) & Journal::status.eq("pending"),
        )
        .count()
        .await?;
        if pending > 0 {
            return Err(PostError::Validation("pending_journals"));
        }
        // Summed in memory like the Ruby step (`es.sum(0.to_d)`): SQL SUM over a SQLite decimal
        // column is a float sum and drifts in the last digits.
        let lines: Vec<(i64, Decimal)> = posted!(book)
            .filter(Journal::effective_date.le(period.ends_on) & Account::is_header.eq(false))
            .select((Entry::account_id, Entry::amount))
            .all()
            .await?;
        let mut per: BTreeMap<i64, (Decimal, i64)> = BTreeMap::new();
        for (account, amount) in lines {
            let e = per.entry(account).or_insert((Decimal::ZERO, 0));
            e.0 += amount;
            e.1 += 1;
        }
        let n = per.len() as i64;
        for (account, (balance, entries)) in per {
            let balance = Some(balance);
            BalanceSnapshot::new()
                .set(BalanceSnapshot::account_id, account)
                .set(BalanceSnapshot::as_of, period.ends_on)
                .set(BalanceSnapshot::balance, z(balance))
                .set(BalanceSnapshot::entries_count, entries as i32)
                .create()
                .await?;
        }
        period
            .change()
            .set(Period::status, "closed".to_string())
            .set(Period::closed_at, Some(posting::now()))
            .update()
            .await?;
        Ok::<_, PostError>(n)
    })
    .await
}

/// G25 close_period.
async fn g25(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let jan = match close_period(db, book, "2026-01-01").await {
        Ok(n) => json!({"snapshots": n, "status": "closed"}),
        Err(e) => post_error(e),
    };
    let feb = match close_period(db, book, "2026-02-01").await {
        Ok(_) => json!("closed"),
        Err(e) => post_error(e),
    };
    json!({"jan": jan, "feb": feb})
}

pub(crate) async fn wallet<E: Executor>(db: &E, book: i64, code: &str) -> Account {
    Account::filter(Account::book_id.eq(book) & Account::code.eq(code))
        .first()
        .on(db)
        .await
        .unwrap()
        .unwrap()
}

/// Place a hold of `amount` on `code` under the account's transaction lock.
async fn place_hold(db: &Db, book: i64, code: &str, reference: &str, amount: Decimal) -> Value {
    let r = db
        .transaction(async |tx| {
            let a = wallet(tx, book, code).await;
            let avail = display(&a.kind, a.balance) - posting::held(tx, *a.id.get()).await?;
            if avail < amount {
                return Err(PostError::Validation("insufficient_funds"));
            }
            Hold::new()
                .set(Hold::reference, reference.to_string())
                .set(Hold::account_id, *a.id.get())
                .set(Hold::amount, amount)
                .set(Hold::status, "active".to_string())
                .set(Hold::expires_at, posting::now() + chrono::Duration::days(7))
                .create()
                .await?;
            Ok::<_, PostError>(avail - amount)
        })
        .await;
    match r {
        Ok(after) => json!({"status": "active", "available_after": dec(after, 4)}),
        Err(e) => post_error(e),
    }
}

/// G26 place_hold.
async fn g26(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    place_hold(db, book, "W-BOB", "step-g26", d("50.0000")).await
}

/// G27 place_hold_insufficient.
async fn g27(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    place_hold(db, book, "W-ALICE", "step-g27", d("800.0000")).await
}

/// G28 capture_hold.
async fn g28(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let r = db
        .transaction(async |tx| {
            let hold = Hold::filter(Hold::reference.eq("H-1"))
                .first()
                .await?
                .unwrap();
            let p = posting::post(
                tx,
                book,
                Some("capture:H-1"),
                day("2026-03-01"),
                "capture",
                &[("W-ALICE", d("200.0000")), ("4100", d("-200.0000"))],
                None,
            )
            .await?;
            hold.change()
                .set(Hold::status, "captured".to_string())
                .set(Hold::journal_id, Some(p.journal_id))
                .update()
                .await?;
            Ok::<_, PostError>(())
        })
        .await;
    if let Err(e) = r {
        return post_error(e);
    }
    let a = wallet(db, book, "W-ALICE").await;
    let disp = display(&a.kind, a.balance);
    let held = posting::held(db, *a.id.get()).await.unwrap();
    let status = Hold::filter(Hold::reference.eq("H-1"))
        .first()
        .await
        .unwrap()
        .unwrap()
        .status;
    json!({"hold_status": status, "display": dec(disp, 4), "available": dec(disp - held, 4)})
}

/// G29 expire_holds.
async fn g29(_db: &Db) -> Value {
    let due = Hold::filter(Hold::status.eq("active") & Hold::expires_at.le(posting::now()));
    let mut refs: Vec<String> = due
        .clone()
        .all()
        .await
        .unwrap()
        .into_iter()
        .map(|h| h.reference)
        .collect();
    refs.sort();
    let n = due
        .change()
        .set(Hold::status, "expired".to_string())
        .update_all()
        .await
        .unwrap();
    json!({"expired": n, "references": refs})
}

/// G30 rename_account_optimistic: two copies read at version 0; the second write is stale.
async fn g30(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let find = || Account::filter(Account::book_id.eq(book) & Account::code.eq("5100"));
    let first = find().first().await.unwrap().unwrap();
    let second = find().first().await.unwrap().unwrap();
    let mut out = Vec::new();
    for copy in [first, second] {
        let outcome = match copy
            .change()
            .set(Account::name, "Cost centre A (North)".to_string())
            .update()
            .await
        {
            Ok(_) => json!("updated"),
            Err(Error::Stale { .. }) => json!({"error": "stale"}),
            Err(e) => panic!("{e}"),
        };
        let name = find().first().await.unwrap().unwrap().name;
        out.push(json!({"outcome": outcome, "name": name}));
    }
    Value::Array(out)
}

/// Journal `ext_ref` with one debit and one credit leg, written without any check.
async fn write_journal<E: Primary + InTransaction>(
    tx: &E,
    book: i64,
    period: i64,
    ext_ref: &str,
    legs: &[(&Account, Decimal)],
) -> Result<i64> {
    let journal = Journal::new()
        .set(Journal::book_id, book)
        .set(Journal::period_id, period)
        .set(Journal::external_ref, Some(ext_ref.to_string()))
        .set(Journal::description, "import".to_string())
        .set(Journal::effective_date, day("2026-03-01"))
        .set(Journal::status, "posted".to_string())
        .set(Journal::posted_at, Some(posting::now()))
        .set(Journal::reverses_id, None)
        .create()
        .on(tx)
        .await?;
    for (i, (a, amt)) in legs.iter().enumerate() {
        Entry::new()
            .set(Entry::journal_id, *journal.id.get())
            .set(Entry::line_no, (i + 1) as i16)
            .set(Entry::account_id, *a.id.get())
            .set(Entry::amount, *amt)
            .set(Entry::currency, a.currency.clone())
            .create()
            .on(tx)
            .await?;
    }
    Ok(*journal.id.get())
}

/// G31 savepoint_import: each journal is written first, then checked, in its own savepoint.
async fn g31(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let r = db
        .transaction(async |tx| {
            let period = *Period::filter(
                Period::book_id.eq(book)
                    & Period::starts_on.le(day("2026-03-01"))
                    & Period::ends_on.ge(day("2026-03-01")),
            )
            .first()
            .await?
            .unwrap()
            .id
            .get();
            let mut accepted = Vec::new();
            let mut rejected = Vec::new();
            for i in 1..=20_i64 {
                let ext_ref = if i == 12 {
                    "anchor-j-1".to_string()
                } else {
                    format!("imp-{i}")
                };
                let credit = if [4, 9, 16].contains(&i) {
                    Decimal::new(i * 100 - 1, 2)
                } else {
                    Decimal::new(i * 100, 2)
                };
                let debit = Decimal::new(i * 100, 2);
                let outcome = tx
                    .transaction(async |sp| {
                        let cash =
                            Account::filter(Account::book_id.eq(book) & Account::code.eq("1000"))
                                .first()
                                .await?
                                .unwrap();
                        let rev =
                            Account::filter(Account::book_id.eq(book) & Account::code.eq("4000"))
                                .first()
                                .await?
                                .unwrap();
                        let jid = write_journal(
                            sp,
                            book,
                            period,
                            &ext_ref,
                            &[(&cash, debit), (&rev, -credit)],
                        )
                        .await?;
                        let sums: Vec<(String, Option<Decimal>)> =
                            Entry::filter(Entry::journal_id.eq(jid))
                                .group(Entry::currency)
                                .select((Entry::currency, sum(Entry::amount)))
                                .all()
                                .await?;
                        if sums.iter().any(|(_, v)| !z(*v).is_zero()) {
                            return Err(PostError::Validation("unbalanced"));
                        }
                        let (cb, cn) = (cash.balance + debit, cash.entries_count + 1);
                        cash.change()
                            .set(Account::balance, cb)
                            .set(Account::entries_count, cn)
                            .update()
                            .await?;
                        let (rb, rn) = (rev.balance - credit, rev.entries_count + 1);
                        rev.change()
                            .set(Account::balance, rb)
                            .set(Account::entries_count, rn)
                            .update()
                            .await?;
                        Ok::<_, PostError>(())
                    })
                    .await;
                match outcome {
                    Ok(()) => accepted.push(ext_ref),
                    Err(e) => {
                        rejected.push(json!({"ref": ext_ref, "error": post_error(e)["error"]}))
                    }
                }
            }
            Ok::<_, Error>(json!({"accepted": accepted, "rejected": rejected}))
        })
        .await;
    r.unwrap()
}

/// G32 nested_savepoints_depth5.
async fn g32(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let day1 = day("2026-03-01");
    let tx = db.begin().await.unwrap();
    let s1 = tx.savepoint("s1").await.unwrap();
    let k = |n: i64| format!("nest-{n}");
    let leg = |n: i64| {
        [
            ("9000", Decimal::new(n * 10_000, 4)),
            ("3000", Decimal::new(-n * 10_000, 4)),
        ]
    };
    posting::post(&s1, book, Some(&k(1)), day1, "nest", &leg(1), None)
        .await
        .unwrap();
    let s2 = s1.savepoint("s2").await.unwrap();
    posting::post(&s2, book, Some(&k(2)), day1, "nest", &leg(2), None)
        .await
        .unwrap();
    let s3 = s2.savepoint("s3").await.unwrap();
    posting::post(&s3, book, Some(&k(3)), day1, "nest", &leg(3), None)
        .await
        .unwrap();
    let s4 = s3.savepoint("s4").await.unwrap();
    posting::post(&s4, book, Some(&k(4)), day1, "nest", &leg(4), None)
        .await
        .unwrap();
    let s5 = s4.savepoint("s5").await.unwrap();
    let p5 = posting::post(&s5, book, Some(&k(5)), day1, "nest", &leg(5), None)
        .await
        .unwrap();
    let bad = Entry::new()
        .set(Entry::journal_id, p5.journal_id)
        .set(Entry::line_no, 3)
        .set(Entry::account_id, -1)
        .set(Entry::amount, Decimal::ONE)
        .set(Entry::currency, "USD".to_string())
        .create()
        .on(&s5)
        .await;
    let bad = bad.unwrap_err();
    assert!(matches!(bad, Error::ForeignKeyViolation(_)), "{bad:?}");
    s5.rollback_to().await.unwrap();
    s5.release().await.unwrap();
    s4.rollback_to().await.unwrap();
    s4.release().await.unwrap();
    s3.release().await.unwrap();
    s2.release().await.unwrap();
    s1.release().await.unwrap();
    tx.commit().await.unwrap();
    let mut refs: Vec<String> =
        Journal::filter(Journal::book_id.eq(book) & Journal::external_ref.starts_with("nest-"))
            .all()
            .await
            .unwrap()
            .into_iter()
            .filter_map(|j| j.external_ref)
            .collect();
    refs.sort();
    let suspense = Account::filter(Account::book_id.eq(book) & Account::code.eq("9000"))
        .first()
        .await
        .unwrap()
        .unwrap();
    json!({"refs": refs, "suspense_balance": dec(suspense.balance, 4)})
}

/// G33 rollback_whole: three postings then an application error.
async fn g33(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let before = Account::filter(Account::book_id.eq(book) & Account::code.eq("1000"))
        .first()
        .await
        .unwrap()
        .unwrap()
        .balance;
    let r: std::result::Result<(), PostError> = db
        .transaction(async |tx| {
            for n in 1..=3 {
                posting::post(
                    tx,
                    book,
                    Some(&format!("rb-{n}")),
                    day("2026-03-01"),
                    "rollback",
                    &[("1000", d("1.00")), ("4000", d("-1.00"))],
                    None,
                )
                .await?;
            }
            Err(PostError::Validation("application_error"))
        })
        .await;
    assert!(r.is_err());
    let journals =
        Journal::filter(Journal::book_id.eq(book) & Journal::external_ref.starts_with("rb-"))
            .count()
            .await
            .unwrap();
    let after = Account::filter(Account::book_id.eq(book) & Account::code.eq("1000"))
        .first()
        .await
        .unwrap()
        .unwrap()
        .balance;
    json!({"journals": journals, "cash_balance_unchanged": before == after})
}

/// G34 bulk_backfill: multi-row inserts, ids by `external_ref`, one aggregate update per account.
async fn g34(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let code = |c: &'static str| Account::filter(Account::book_id.eq(book) & Account::code.eq(c));
    let acct_5000 = code("5000").first().await.unwrap().unwrap();
    let acct_1000 = code("1000").first().await.unwrap().unwrap();
    let (before_5000, before_1000) = (acct_5000.balance, acct_1000.balance);
    let (r, delta) = db
        .transaction(async |_tx| {
            let period = *Period::filter(
                Period::book_id.eq(book)
                    & Period::starts_on.le(day("2026-03-01"))
                    & Period::ends_on.ge(day("2026-03-01")),
            )
            .first()
            .await?
            .unwrap()
            .id
            .get();
            // The ids are the ones the two reads above already hold (no second lookup).
            let (a5000, a1000) = (*acct_5000.id.get(), *acct_1000.id.get());
            let mut journals = 0;
            for chunk in (1..=5000_i64).collect::<Vec<_>>().chunks(1000) {
                let rows: Vec<_> = chunk
                    .iter()
                    .map(|i| {
                        Journal::new()
                            .set(Journal::book_id, book)
                            .set(Journal::period_id, period)
                            .set(Journal::external_ref, Some(format!("bf-{i}")))
                            .set(Journal::description, "backfill".to_string())
                            .set(Journal::effective_date, day("2026-03-01"))
                            .set(Journal::status, "posted".to_string())
                            .set(Journal::posted_at, Some(posting::now()))
                            .set(Journal::reverses_id, None)
                    })
                    .collect();
                journals += Journal::insert_all(rows).run().await?;
            }
            let ids: BTreeMap<String, i64> = Journal::filter(
                Journal::book_id.eq(book) & Journal::external_ref.starts_with("bf-"),
            )
            .all()
            .await?
            .into_iter()
            .filter_map(|j| Some((j.external_ref?, *j.id.get())))
            .collect();
            let mut entries = 0;
            let mut delta = Decimal::ZERO;
            for chunk in (1..=5000_i64).collect::<Vec<_>>().chunks(500) {
                let mut rows = Vec::new();
                for i in chunk {
                    let amt = Decimal::new((i % 97) * 100 + 25, 2);
                    delta += amt;
                    let jid = ids[&format!("bf-{i}")];
                    rows.push(
                        Entry::new()
                            .set(Entry::journal_id, jid)
                            .set(Entry::line_no, 1)
                            .set(Entry::account_id, a5000)
                            .set(Entry::amount, amt)
                            .set(Entry::currency, "USD".to_string()),
                    );
                    rows.push(
                        Entry::new()
                            .set(Entry::journal_id, jid)
                            .set(Entry::line_no, 2)
                            .set(Entry::account_id, a1000)
                            .set(Entry::amount, -amt)
                            .set(Entry::currency, "USD".to_string()),
                    );
                }
                entries += Entry::insert_all(rows).run().await?;
            }
            code("5000")
                .change()
                .set(Account::balance, Account::balance + delta)
                .set(Account::entries_count, Account::entries_count + 5000)
                .keep_version()
                .update_all()
                .await?;
            code("1000")
                .change()
                .set(Account::balance, Account::balance - delta)
                .set(Account::entries_count, Account::entries_count + 5000)
                .keep_version()
                .update_all()
                .await?;
            Ok::<_, Error>(((journals, entries), delta))
        })
        .await
        .unwrap();
    let _ = delta;
    let after_5000 = code("5000").first().await.unwrap().unwrap().balance;
    let after_1000 = code("1000").first().await.unwrap().unwrap().balance;
    json!({"journals": r.0, "entries": r.1,
           "delta_5000": dec(after_5000 - before_5000, 4),
           "delta_1000": dec(after_1000 - before_1000, 4)})
}

/// G35 recompute_balances: per-account repair from posted entries.
async fn g35(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    // In memory like the Ruby step: a SQL SUM over a SQLite decimal column drifts (float sum).
    let mut sums: BTreeMap<i64, (Decimal, i64)> = BTreeMap::new();
    for (id, amount) in posted!(book)
        .select((Entry::account_id, Entry::amount))
        .all()
        .await
        .unwrap()
    {
        let e = sums.entry(id).or_insert((Decimal::ZERO, 0));
        e.0 += amount;
        e.1 += 1;
    }
    let mut changed = 0;
    db.transaction(async |_tx| {
        for (id, a) in accounts(db, book).await {
            let (balance, n) = sums.get(&id).copied().unwrap_or((Decimal::ZERO, 0));
            if a.balance != balance || i64::from(a.entries_count) != n {
                a.change()
                    .set(Account::balance, balance)
                    .set(Account::entries_count, n as i32)
                    .update()
                    .await?;
                changed += 1;
            }
        }
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    json!({"changed": changed})
}

/// G36 decimal_extremes.
async fn g36(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    for code in ["X-MIN", "X-MAX"] {
        Account::new()
            .set(Account::book_id, book)
            .set(Account::code, code.to_string())
            .set(Account::name, code.to_string())
            .set(Account::kind, "asset".to_string())
            .set(Account::currency, "USD".to_string())
            .set(Account::parent_id, None)
            .set(Account::is_header, false)
            .set(Account::allow_negative, false)
            .set(Account::overdraft_group, None)
            .set(Account::balance, Decimal::ZERO)
            .set(Account::entries_count, 0)
            .set(Account::closed_at, None)
            .create()
            .await
            .unwrap();
    }
    let post = |legs: Vec<(&'static str, Decimal)>| async move {
        db.transaction(async |tx| {
            posting::post(tx, book, None, day("2026-03-01"), "extremes", &legs, None).await
        })
        .await
    };
    let small = match post(vec![("X-MIN", d("0.0001")), ("X-MAX", d("-0.0001"))]).await {
        Ok(_) => json!("posted"),
        Err(e) => post_error(e),
    };
    // SQLite keeps 15 digits of a decimal, and the balance it is added to has four after the point.
    let big = d(match db.dialect() {
        loco_orm::Dialect::Sqlite => "99999999999.99",
        _ => "9999999999999999.99",
    });
    post(vec![("X-MAX", big), ("9000", -big)]).await.unwrap();
    let max = Account::filter(Account::book_id.eq(book) & Account::code.eq("X-MAX"))
        .first()
        .await
        .unwrap()
        .unwrap();
    json!({"small": small, "max_balance": dec(max.balance, 4)})
}
