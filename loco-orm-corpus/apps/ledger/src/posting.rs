//! The SPEC section 6 posting rule on the Loco side: one transaction, validation in the SPEC
//! order, balances and counters moved with typed writes.

use std::collections::BTreeMap;

use loco_orm::prelude::*;
use loco_orm::{InTransaction, Primary};

use crate::schema::{Account, Currency, Entry, Hold, Journal, Period};

/// The fixed clock of every write step (both sides stamp this instant).
pub fn now() -> Timestamp {
    "2026-03-01T12:00:00Z".parse().unwrap()
}

#[derive(Debug)]
pub enum PostError {
    Validation(&'static str),
    Db(Error),
}

impl From<Error> for PostError {
    fn from(e: Error) -> Self {
        PostError::Db(e)
    }
}

impl loco_orm::AsDbError for PostError {
    fn as_db_error(&self) -> Option<&Error> {
        match self {
            PostError::Db(e) => Some(e),
            PostError::Validation(_) => None,
        }
    }
}

pub struct Posted {
    pub journal_id: i64,
    pub created: bool,
}

/// Sum of the active holds on an account.
pub async fn held<E: Executor>(_db: &E, account: i64) -> Result<Decimal> {
    Ok(
        Hold::filter(Hold::account_id.eq(account) & Hold::status.eq("active"))
            .sum(Hold::amount)
            .await?
            .unwrap_or(Decimal::ZERO),
    )
}

fn display(kind: &str, v: Decimal) -> Decimal {
    if kind == "asset" || kind == "expense" {
        v
    } else {
        -v
    }
}

/// Post `legs` (account code, signed amount) to `book`. `Ok(created = false)` when the
/// `external_ref` already exists (nothing written).
pub async fn post<E: Primary + InTransaction>(
    tx: &E,
    book: i64,
    external_ref: Option<&str>,
    effective: Date,
    description: &str,
    legs: &[(&str, Decimal)],
    reverses: Option<i64>,
) -> std::result::Result<Posted, PostError> {
    if let Some(r) = external_ref
        && let Some(j) = Journal::filter(Journal::book_id.eq(book) & Journal::external_ref.eq(r))
            .first()
            .on(tx)
            .await?
    {
        return Ok(Posted {
            journal_id: *j.id.get(),
            created: false,
        });
    }
    // One read of every account the legs name (Rails reads the book's accounts once).
    let codes: Vec<String> = {
        let mut c: Vec<String> = legs.iter().map(|(code, _)| (*code).to_string()).collect();
        c.sort();
        c.dedup();
        c
    };
    let accts: BTreeMap<String, Account> = Account::filter(
        Account::book_id.eq(book)
            & Account::code.in_list(codes.iter().map(String::as_str).collect::<Vec<_>>()),
    )
    .all()
    .on(tx)
    .await?
    .into_iter()
    .map(|a| (a.code.clone(), a))
    .collect();
    if legs.iter().any(|(code, _)| !accts.contains_key(*code)) {
        return Err(PostError::Validation("account_missing"));
    }
    // unbalanced
    let mut per_ccy: BTreeMap<String, Decimal> = BTreeMap::new();
    for (code, amt) in legs {
        *per_ccy.entry(accts[*code].currency.clone()).or_default() += *amt;
    }
    if per_ccy.values().any(|v| !v.is_zero()) {
        return Err(PostError::Validation("unbalanced"));
    }
    // period_closed
    let period = Period::filter(
        Period::book_id.eq(book) & Period::starts_on.le(effective) & Period::ends_on.ge(effective),
    )
    .first()
    .on(tx)
    .await?
    .ok_or(PostError::Validation("period_closed"))?;
    if period.status == "closed" {
        return Err(PostError::Validation("period_closed"));
    }
    // account_closed / header_account
    for (code, _) in legs {
        let a = &accts[*code];
        if a.closed_at.is_some() {
            return Err(PostError::Validation("account_closed"));
        }
        if a.is_header {
            return Err(PostError::Validation("header_account"));
        }
    }
    // precision
    for (code, amt) in legs {
        let minor = Currency::filter(Currency::code.eq(accts[*code].currency.as_str()))
            .first()
            .on(tx)
            .await?
            .map_or(2, |c| c.minor_units as u32);
        if amt.normalize().scale() > minor {
            return Err(PostError::Validation("precision"));
        }
    }
    // insufficient_funds (balances read inside the transaction; SQLite has no row lock)
    let mut delta: BTreeMap<i64, Decimal> = BTreeMap::new();
    let mut count: BTreeMap<i64, i32> = BTreeMap::new();
    for (code, amt) in legs {
        let id = *accts[*code].id.get();
        *delta.entry(id).or_default() += *amt;
        *count.entry(id).or_default() += 1;
    }
    for a in accts.values() {
        let id = *a.id.get();
        if a.allow_negative && a.overdraft_group.is_none() {
            continue;
        }
        let new_display = display(&a.kind, a.balance + delta[&id]);
        if !a.allow_negative && new_display - held(tx, id).await? < Decimal::ZERO {
            return Err(PostError::Validation("insufficient_funds"));
        }
        if let Some(g) = &a.overdraft_group {
            let members = Account::filter(
                Account::book_id.eq(book) & Account::overdraft_group.eq(g.as_str()),
            )
            .all()
            .on(tx)
            .await?;
            let mut total = Decimal::ZERO;
            for m in members {
                let d = delta.get(m.id.get()).copied().unwrap_or(Decimal::ZERO);
                total += display(&m.kind, m.balance + d);
            }
            if total < Decimal::ZERO {
                return Err(PostError::Validation("insufficient_funds"));
            }
        }
    }
    // write
    let journal = Journal::new()
        .set(Journal::book_id, book)
        .set(Journal::period_id, *period.id.get())
        .set(Journal::external_ref, external_ref.map(str::to_string))
        .set(Journal::description, description.to_string())
        .set(Journal::effective_date, effective)
        .set(Journal::status, "posted".to_string())
        .set(Journal::posted_at, Some(now()))
        .set(Journal::reverses_id, reverses)
        .create()
        .on(tx)
        .await?;
    for (i, (code, amt)) in legs.iter().enumerate() {
        let a = &accts[*code];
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
    for a in accts.into_values() {
        let id = *a.id.get();
        let (balance, n) = (a.balance + delta[&id], a.entries_count + count[&id]);
        a.change()
            .set(Account::balance, balance)
            .set(Account::entries_count, n)
            .update()
            .on(tx)
            .await?;
    }
    Ok(Posted {
        journal_id: *journal.id.get(),
        created: true,
    })
}
