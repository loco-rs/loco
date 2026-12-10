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
use crate::schema::{Account, Entry, Hold, Journal, Period};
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
    ("G44", |db| Box::pin(g44(db)), true),
    ("G45", |db| Box::pin(g45(db)), true),
    ("G46", |db| Box::pin(g46(db)), true),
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

// ---- G44-G46 (KPI15 faults on the ledger, D1353): after each fault the ledger balances and no
// posting is partial.

/// The ledger invariants: every journal sums to zero and has legs, and every account's balance
/// is the sum of its posted entries (the cached balance ignores a pending journal, inv04).
async fn ledger_check(db: &Db) -> Value {
    use std::collections::{BTreeMap, BTreeSet};
    let entries = Entry::filter(Entry::line_no.gt(0_i16))
        .all(db)
        .await
        .unwrap();
    let mut per_journal: BTreeMap<i64, (Decimal, usize)> = BTreeMap::new();
    let mut per_account: BTreeMap<i64, Decimal> = BTreeMap::new();
    let all_journals = Journal::filter(Journal::book_id.gt(0_i64))
        .all(db)
        .await
        .unwrap();
    let posted: BTreeSet<i64> = all_journals
        .iter()
        .filter(|j| j.status == "posted")
        .map(|j| *j.id.get())
        .collect();
    for e in &entries {
        let j = per_journal.entry(e.journal_id).or_default();
        j.0 += e.amount;
        j.1 += 1;
        if posted.contains(&e.journal_id) {
            *per_account.entry(e.account_id).or_default() += e.amount;
        }
    }
    let journals: BTreeSet<i64> = all_journals.iter().map(|j| *j.id.get()).collect();
    let unbalanced = per_journal
        .values()
        .filter(|(sum, _)| !sum.is_zero())
        .count();
    let partial = per_journal.values().filter(|(_, n)| *n < 2).count();
    let orphan_entries = per_journal.keys().filter(|k| !journals.contains(k)).count();
    let empty_journals = journals
        .iter()
        .filter(|j| !per_journal.contains_key(j))
        .count();
    let mismatched = Account::filter(Account::book_id.gt(0_i64))
        .all(db)
        .await
        .unwrap()
        .iter()
        .filter(|a| {
            a.balance
                != per_account
                    .get(a.id.get())
                    .copied()
                    .unwrap_or(Decimal::ZERO)
        })
        .count();
    json!({
        "unbalanced": unbalanced,
        "partial": partial,
        "orphan_entries": orphan_entries,
        "empty_journals": empty_journals,
        "balance_mismatch": mismatched,
    })
}

async fn period_of(tx: &impl Executor, book: i64) -> i64 {
    *Period::filter(
        Period::book_id.eq(book)
            & Period::starts_on.le(day("2026-03-01"))
            & Period::ends_on.ge(day("2026-03-01")),
    )
    .first(tx)
    .await
    .unwrap()
    .unwrap()
    .id
    .get()
}

async fn count_ref(db: &Db, book: i64, r: &str) -> i64 {
    Journal::filter(Journal::book_id.eq(book) & Journal::external_ref.eq(r))
        .count(db)
        .await
        .unwrap()
}

/// G44 kill_between_debit_credit: the connection is killed after the debit leg is written and
/// before the credit leg.
async fn g44(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let (proxy, via) = faultproxy::Proxy::start(&url()).await;
    let through = Db::connect_with(
        ConnectOptions::new(via)
            .max_connections(1)
            .clock(FixedClock(posting::now())),
    )
    .await
    .expect("connect");
    let (alice, carol) = (
        crate::steps::wallet(db, book, "W-ALICE").await,
        crate::steps::wallet(db, book, "W-CAROL").await,
    );
    let period = period_of(db, book).await;
    let r = through
        .transaction(async |tx| -> loco_orm::Result<()> {
            let j = Journal::new()
                .book_id(book)
                .period_id(period)
                .external_ref(Some("kill-1".to_string()))
                .description("G44".to_string())
                .effective_date(day("2026-03-01"))
                .status("posted".to_string())
                .posted_at(Some(posting::now()))
                .reverses_id(None)
                .create(tx)
                .await?;
            Entry::new()
                .journal_id(*j.id.get())
                .line_no(1)
                .account_id(*alice.id.get())
                .amount(d("5.00"))
                .currency("USD".to_string())
                .create(tx)
                .await?;
            proxy.close_all();
            Entry::new()
                .journal_id(*j.id.get())
                .line_no(2)
                .account_id(*carol.id.get())
                .amount(d("-5.00"))
                .currency("USD".to_string())
                .create(tx)
                .await?;
            Ok(())
        })
        .await;
    proxy.pass();
    let error = match r {
        Ok(()) => json!(null),
        Err(e) => json!(e.label()),
    };
    json!({
        "error": error,
        "journals": count_ref(db, book, "kill-1").await,
        "ledger": ledger_check(db).await,
    })
}

/// G45 deferred_constraint_commit: a deferred constraint trigger (journals must sum to zero)
/// fails the commit of an unbalanced journal; a balanced one still posts.
async fn g45(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    // deferred(raw): no typed DDL for a constraint trigger; the statements are test setup only.
    for sql in [
        "CREATE FUNCTION ledger_balanced() RETURNS trigger AS $$ BEGIN \
         IF (SELECT sum(amount) FROM entries WHERE journal_id = NEW.journal_id) <> 0 THEN \
         RAISE EXCEPTION 'journal does not balance' USING ERRCODE = 'check_violation'; END IF; \
         RETURN NULL; END $$ LANGUAGE plpgsql",
        "CREATE CONSTRAINT TRIGGER ledger_balanced AFTER INSERT ON entries DEFERRABLE \
         INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION ledger_balanced()",
    ] {
        loco_orm::raw::execute(sql).run(db).await.expect("setup");
    }
    let (alice, carol) = (
        crate::steps::wallet(db, book, "W-ALICE").await,
        crate::steps::wallet(db, book, "W-CAROL").await,
    );
    let period = period_of(db, book).await;
    let bad = db
        .transaction(async |tx| -> loco_orm::Result<()> {
            let j = Journal::new()
                .book_id(book)
                .period_id(period)
                .external_ref(Some("def-bad".to_string()))
                .description("G45".to_string())
                .effective_date(day("2026-03-01"))
                .status("posted".to_string())
                .posted_at(Some(posting::now()))
                .reverses_id(None)
                .create(tx)
                .await?;
            for (i, (a, amt)) in [(&alice, d("10.00")), (&carol, d("-5.00"))]
                .iter()
                .enumerate()
            {
                Entry::new()
                    .journal_id(*j.id.get())
                    .line_no(i as i16 + 1)
                    .account_id(*a.id.get())
                    .amount(*amt)
                    .currency("USD".to_string())
                    .create(tx)
                    .await?;
            }
            Ok(())
        })
        .await;
    let good = db
        .transaction(async |tx| {
            posting::post(
                tx,
                book,
                Some("def-ok"),
                day("2026-03-01"),
                "G45",
                &[("W-ALICE", d("2.00")), ("W-CAROL", d("-2.00"))],
                None,
            )
            .await
        })
        .await;
    for sql in [
        "DROP TRIGGER ledger_balanced ON entries",
        "DROP FUNCTION ledger_balanced()",
    ] {
        loco_orm::raw::execute(sql).run(db).await.expect("teardown");
    }
    json!({
        "bad": bad.map_or_else(|e| e.label().to_string(), |()| "committed".to_string()),
        "bad_journals": count_ref(db, book, "def-bad").await,
        "good": good.is_ok(),
        "good_journals": count_ref(db, book, "def-ok").await,
        "ledger": ledger_check(db).await,
    })
}

/// G46 pool_exhaustion_during_transfers: four connections, all held by open transfers; eight
/// more transfers cannot get one and time out; the four then commit.
async fn g46(db: &Db) -> Value {
    let book = book_id(db, "acme-us").await;
    let db = Db::connect_with(
        ConnectOptions::new(url())
            .max_connections(4)
            .acquire_timeout(Duration::from_millis(300))
            .clock(FixedClock(posting::now())),
    )
    .await
    .expect("connect");
    let held = Arc::new(Barrier::new(12));
    let done = Arc::new(Barrier::new(12));
    let mut outs: Vec<String> = race(&db, 12, move |k, db| {
        let (held, done) = (held.clone(), done.clone());
        async move {
            if k < 4 {
                // A stale-object error (#[lock_version]) is not retried by `Retry`, as in Rails;
                // the holder retries it by hand, as the Ruby side does with `with_retry`.
                let mut attempt = 0u32;
                let r = loop {
                    let r = db
                        .transaction(async |tx| {
                            if attempt == 0 {
                                held.wait().await;
                                done.wait().await;
                            }
                            g46_transfer(tx, book).await
                        })
                        .await;
                    let stale = matches!(&r, Err(PostError::Db(e)) if e.label() == "stale");
                    if stale && attempt < 20 {
                        attempt += 1;
                        tokio::time::sleep(Duration::from_millis(2)).await;
                        continue;
                    }
                    break r;
                };
                match r {
                    Ok(_) => "ok".to_string(),
                    Err(PostError::Db(e)) => format!("holder:{}", e.label()),
                    Err(PostError::Validation(v)) => v.to_string(),
                }
            } else {
                held.wait().await;
                let r = db
                    .transaction(async |tx| g46_transfer(tx, book).await)
                    .await;
                done.wait().await;
                match r {
                    Ok(_) => "ok".to_string(),
                    Err(PostError::Db(e)) => e.label().to_string(),
                    Err(PostError::Validation(v)) => v.to_string(),
                }
            }
        }
    })
    .await;
    outs.sort_unstable();
    let mut summary: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for o in &outs {
        *summary.entry(o.clone()).or_default() += 1;
    }
    json!({"outcomes": summary, "ledger": ledger_check(&db).await})
}

async fn g46_transfer(
    tx: &Transaction<'_>,
    book: i64,
) -> std::result::Result<posting::Posted, PostError> {
    posting::post(
        tx,
        book,
        None,
        day("2026-03-01"),
        "G46",
        &[("W-ALICE", d("1.00")), ("W-CAROL", d("-1.00"))],
        None,
    )
    .await
}
