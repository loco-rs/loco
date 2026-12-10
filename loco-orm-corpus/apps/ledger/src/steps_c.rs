//! G37-G43 (SPEC section 6): concurrency and fault steps on the typed API. Every step opens
//! its own pool sized for its tasks (one connection per task, `FixedClock`); the tasks are
//! released together by a barrier. Retry is the typed `TxOptions::retry` (the whole block runs
//! again on a deadlock or serialization failure).
//!
//! G37, G38, G39, G42 and G43 need PostgreSQL (serialization failures, a row-lock deadlock, a
//! cut connection, a statement timeout); `applicable` leaves them out of a SQLite run, which
//! the Ruby side does the same way (GAPS_concurrency.md).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use loco_orm::expr::count_of;
use loco_orm::prelude::*;
use loco_orm::{alias, ConnectOptions, FixedClock, Isolation, Retry, TxOptions};
use serde_json::{json, Value};
use tokio::sync::Barrier;

use crate::posting::{self, PostError};
use crate::schema::{Account, Entry, Hold, Journal};
use crate::steps::{book_id, d, day, dec, display, post_error, Step};

/// The database URL of the run, set by `main`.
pub static URL: OnceLock<String> = OnceLock::new();

#[path = "../../../../loco-orm/tests/faultproxy/mod.rs"]
#[allow(dead_code)]
mod faultproxy;

alias!(Other = Entry as "e2");

pub const ALL: &[(&str, Step, bool)] = &[
    ("G37", |db| Box::pin(g37(db)), true),
    ("G38", |db| Box::pin(g38(db)), true),
    ("G39", |db| Box::pin(g39(db)), true),
    ("G40", |db| Box::pin(g40(db)), false),
    ("G41", |db| Box::pin(g41(db)), false),
    ("G42", |db| Box::pin(g42(db)), true),
    ("G43", |db| Box::pin(g43(db)), true),
];

/// Does the step run on this database (the PG-only ones are not on SQLite)?
pub fn applicable(pg_only: bool) -> bool {
    !pg_only || is_pg()
}

fn url() -> String {
    URL.get().expect("url").clone()
}

fn is_pg() -> bool {
    url().starts_with("postgres")
}

async fn pool(size: u32) -> Db {
    Db::connect_with(
        ConnectOptions::new(url())
            .max_connections(size)
            .clock(FixedClock(posting::now())),
    )
    .await
    .expect("connect")
}

/// Run `n` jobs concurrently (one connection each); each waits at the barrier, then runs
/// `job(k, db)`. Polled together, so no `Send` bound on the transaction closures.
async fn race<F, Fut, T>(db: &Db, n: usize, job: F) -> Vec<T>
where
    F: Fn(usize, Db) -> Fut,
    Fut: std::future::Future<Output = T>,
{
    let barrier = Arc::new(Barrier::new(n));
    let jobs = (0..n).map(|k| {
        let (b, d) = (barrier.clone(), db.clone());
        let fut = job(k, d);
        async move {
            b.wait().await;
            fut.await
        }
    });
    futures::future::join_all(jobs).await
}

fn serializable() -> TxOptions {
    TxOptions::new()
        .isolation(Isolation::Serializable)
        .retry(Retry::times(50).backoff(Duration::from_millis(1), Duration::from_millis(20)))
}

/// A wallet read, under a row lock where the database has one (SQLite's transaction is
/// already the single writer).
async fn wallet_locked(
    tx: &Transaction<'_>,
    book: i64,
    code: &str,
) -> std::result::Result<Account, PostError> {
    let q = Account::filter(Account::book_id.eq(book) & Account::code.eq(code));
    let found = if is_pg() {
        q.for_update().first(tx).await?
    } else {
        q.first(tx).await?
    };
    Ok(found.expect("wallet"))
}

async fn display_balance(db: &Db, book: i64, code: &str) -> String {
    let a = crate::steps::wallet(db, book, code).await;
    let v = display(&a.kind, a.balance);
    dec(if v.is_zero() { Decimal::ZERO } else { v }, 4)
}

/// G37 serializable_transfers: 16 tasks x 5 transfers of 10.00 W-BOB -> W-CAROL, each in its
/// own SERIALIZABLE transaction without row locks.
async fn g37(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let db = pool(16).await;
    let outs = race(&db, 16, move |_, db| async move {
        let mut v = Vec::new();
        for _ in 0..5 {
            let r = db
                .transaction_with(serializable(), async |tx| {
                    posting::post(
                        tx,
                        book,
                        None,
                        day("2026-03-01"),
                        "G37",
                        &[("W-BOB", d("10.00")), ("W-CAROL", d("-10.00"))],
                        None,
                    )
                    .await
                })
                .await;
            v.push(match r {
                Ok(_) => "ok",
                Err(PostError::Validation("insufficient_funds")) => "rejected",
                Err(PostError::Validation(r)) => panic!("{r}"),
                Err(PostError::Db(e)) => panic!("{e}"),
            });
        }
        v
    })
    .await;
    let outs: Vec<&str> = outs.into_iter().flatten().collect();
    json!({
        "succeeded": outs.iter().filter(|o| **o == "ok").count(),
        "rejected": outs.iter().filter(|o| **o == "rejected").count(),
        "bob": display_balance(&db, book, "W-BOB").await,
        "carol": display_balance(&db, book, "W-CAROL").await,
    })
}

/// G38 write_skew_overdraft_group: two SERIALIZABLE withdrawals of 150.00 against a joint
/// group worth 200.00; both read the group before either writes.
async fn g38(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let db = pool(2).await;
    let gate = Arc::new(Barrier::new(2));
    let mut outs: Vec<&str> = race(&db, 2, move |k, db| {
        let gate = gate.clone();
        async move {
            let mine = if k == 0 { "W-JOINT-A" } else { "W-JOINT-B" };
            let attempts = AtomicU32::new(0);
            let r = db
                .transaction_with(serializable(), async |tx| {
                    let members = Account::filter(
                        Account::book_id.eq(book) & Account::code.starts_with("W-JOINT-"),
                    )
                    .all(tx)
                    .await?;
                    let sum: Decimal = members.iter().map(|a| display(&a.kind, a.balance)).sum();
                    if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                        gate.wait().await;
                    }
                    if sum - d("150.00") < Decimal::ZERO {
                        return Err(PostError::Validation("insufficient_funds"));
                    }
                    posting::post(
                        tx,
                        book,
                        None,
                        day("2026-03-01"),
                        "G38",
                        &[(mine, d("150.00")), ("1000", d("-150.00"))],
                        None,
                    )
                    .await
                })
                .await;
            match r {
                Ok(_) => "ok",
                Err(PostError::Validation("insufficient_funds")) => "rejected",
                Err(PostError::Validation(r)) => panic!("{r}"),
                Err(PostError::Db(e)) => panic!("{e}"),
            }
        }
    })
    .await;
    outs.sort_unstable();
    let group: Decimal =
        Account::filter(Account::book_id.eq(book) & Account::code.starts_with("W-JOINT-"))
            .all(&db)
            .await
            .unwrap()
            .iter()
            .map(|a| display(&a.kind, a.balance))
            .sum();
    json!({"outcomes": outs, "group_sum": dec(group, 4)})
}

/// G39 deadlock_opposite_transfers: each task locks its source wallet first, waits for the
/// other, then locks its destination; the victim retries (at most 5).
async fn g39(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let db = pool(2).await;
    let gate = Arc::new(Barrier::new(2));
    race(&db, 2, move |k, db| {
        let gate = gate.clone();
        async move {
            let (src, dst) = if k == 0 {
                ("W-ALICE", "W-CAROL")
            } else {
                ("W-CAROL", "W-ALICE")
            };
            let attempts = AtomicU32::new(0);
            let options = TxOptions::new().retry(
                Retry::times(5).backoff(Duration::from_millis(1), Duration::from_millis(20)),
            );
            db.transaction_with(options, async |tx| {
                wallet_locked(tx, book, src).await?;
                if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                    gate.wait().await;
                }
                wallet_locked(tx, book, dst).await?;
                posting::post(
                    tx,
                    book,
                    None,
                    day("2026-03-01"),
                    "G39",
                    &[(src, d("5.00")), (dst, d("-5.00"))],
                    None,
                )
                .await
            })
            .await
            .unwrap_or_else(|e| panic!("{e:?}"));
        }
    })
    .await;
    json!({
        "alice": display_balance(&db, book, "W-ALICE").await,
        "carol": display_balance(&db, book, "W-CAROL").await,
    })
}

/// G40 idempotent_post_race: 8 tasks post the same `external_ref`.
async fn g40(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let db = pool(8).await;
    let mut outs: Vec<&str> = race(&db, 8, move |_, db| async move {
        for _ in 0..4 {
            let r = db
                .transaction(async |tx| {
                    posting::post(
                        tx,
                        book,
                        Some("race-1"),
                        day("2026-03-01"),
                        "G40",
                        &[("1000", d("10.00")), ("4000", d("-10.00"))],
                        None,
                    )
                    .await
                })
                .await;
            match r {
                Ok(p) => return if p.created { "created" } else { "existing" },
                Err(PostError::Db(e)) if e.is_unique_violation() => {}
                Err(PostError::Validation(r)) => panic!("{r}"),
                Err(PostError::Db(e)) => panic!("{e}"),
            }
        }
        panic!("race-1 never settled")
    })
    .await;
    outs.sort_unstable();
    let journals = Journal::filter(Journal::book_id.eq(book) & Journal::external_ref.eq("race-1"))
        .count(&db)
        .await
        .unwrap();
    json!({
        "outcomes": outs,
        "journals": journals,
        "cash_balance": dec(crate::steps::wallet(&db, book, "1000").await.balance, 4),
    })
}

/// G41 hold_race: 8 tasks each place a hold of 150.0000 on W-BOB under a row lock.
async fn g41(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let db = pool(8).await;
    let outs: Vec<&str> = race(&db, 8, move |k, db| async move {
        let r = db
            .transaction(async |tx| {
                let a = wallet_locked(tx, book, "W-BOB").await?;
                let avail = display(&a.kind, a.balance) - posting::held(tx, *a.id.get()).await?;
                if avail < d("150.0000") {
                    return Err(PostError::Validation("insufficient_funds"));
                }
                Hold::new()
                    .reference(format!("race-{k}"))
                    .account_id(*a.id.get())
                    .amount(d("150.0000"))
                    .status("active".to_string())
                    .expires_at(posting::now() + chrono::Duration::days(7))
                    .create(tx)
                    .await?;
                Ok(())
            })
            .await;
        match r {
            Ok(()) => "ok",
            Err(PostError::Validation("insufficient_funds")) => "rejected",
            Err(PostError::Validation(r)) => panic!("{r}"),
            Err(PostError::Db(e)) => panic!("{e}"),
        }
    })
    .await;
    let bob = crate::steps::wallet(&db, book, "W-BOB").await;
    json!({
        "succeeded": outs.iter().filter(|o| **o == "ok").count(),
        "rejected": outs.iter().filter(|o| **o == "rejected").count(),
        "active_total": dec(posting::held(&db, *bob.id.get()).await.unwrap(), 4),
    })
}

/// G42 connection_lost_on_commit: the fault proxy cuts the connection when the commit is
/// sent; afterwards the state is all or nothing.
async fn g42(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let before = (
        crate::steps::wallet(db, book, "1000").await.balance,
        crate::steps::wallet(db, book, "4000").await.balance,
    );
    let (proxy, via) = faultproxy::Proxy::start(&url()).await;
    let through = Db::connect_with(
        ConnectOptions::new(via)
            .max_connections(1)
            .clock(FixedClock(posting::now())),
    )
    .await
    .expect("connect");
    proxy.mode(faultproxy::Mode::CutOn {
        pattern: b"COMMIT",
        forward: false,
    });
    let r = through
        .transaction(async |tx| {
            posting::post(
                tx,
                book,
                Some("cut-1"),
                day("2026-03-01"),
                "G42",
                &[("1000", d("1.00")), ("4000", d("-1.00"))],
                None,
            )
            .await
        })
        .await;
    proxy.pass();
    let error = match r {
        Ok(_) => json!(null),
        Err(PostError::Db(e)) => json!(e.label()),
        Err(e) => post_error(e),
    };
    // A fresh connection (the caller's pool, not the cut one).
    let journals = Journal::filter(Journal::book_id.eq(book) & Journal::external_ref.eq("cut-1"))
        .all(db)
        .await
        .unwrap();
    let after = (
        crate::steps::wallet(db, book, "1000").await.balance,
        crate::steps::wallet(db, book, "4000").await.balance,
    );
    let all_or_nothing = match journals.as_slice() {
        [] => after == before,
        [j] => {
            let legs = Entry::filter(Entry::journal_id.eq(*j.id.get()))
                .count(db)
                .await
                .unwrap();
            legs == 2 && after.0 == before.0 + d("1.00") && after.1 == before.1 - d("1.00")
        }
        _ => false,
    };
    json!({"error": error, "all_or_nothing": all_or_nothing})
}

/// G43 statement_timeout_report: G02's join inflated by a self-join of `entries` on
/// `account_id`, run under a 1 ms statement timeout; then a plain count on the same pool.
async fn g43(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let r = db
        .transaction_with(
            TxOptions::new().statement_timeout(Duration::from_millis(1)),
            async |tx| {
                Entry::query()
                    .join_on::<Journal, _, _>(Entry::journal_id.eq(Journal::id.raw()))
                    .join_on::<Account, _, _>(Entry::account_id.eq(Account::id.raw()))
                    .join_as::<Other, _, _>(Entry::account_id.eq(Other::col(Entry::account_id)))
                    .filter(Journal::book_id.eq(book) & Journal::status.eq("posted"))
                    .select(count_of(Entry::id))
                    .one(tx)
                    .await
            },
        )
        .await;
    let report = match r {
        Ok(n) => json!({"rows": n}),
        Err(e) => json!({"error": e.label()}),
    };
    let after = Journal::query().count(db).await.unwrap();
    json!({"report": report, "after": after})
}
