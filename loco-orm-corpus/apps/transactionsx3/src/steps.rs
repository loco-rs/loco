//! transactionsx3 steps T01..T07 (D2116): nested requires_new, savepoint rollback under an outer commit,
//! `Rollback` swallowed, isolation levels, raising commit/rollback callbacks, a closed connection.

use std::future::Future;
use std::pin::Pin;

use loco_orm::exec::{Isolation, TxOptions};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use serde_json::{json, Value};

use crate::schema::*;

pub type Step = for<'a> fn(&'a Db) -> Pin<Box<dyn Future<Output = Value> + 'a>>;

pub const ALL: &[(&str, Step)] = &[
    ("T01", |db| Box::pin(t01(db))),
    ("T02", |db| Box::pin(t02(db))),
    ("T03", |db| Box::pin(t03(db))),
    ("T04", |db| Box::pin(t04(db))),
    ("T05", |db| Box::pin(t05(db))),
    ("T06", |db| Box::pin(t06(db))),
    ("T07", |db| Box::pin(t07(db))),
];

async fn exists(_db: &Db, name: &str) -> bool {
    Account::filter(Account::name.eq(name))
        .exists()
        .await
        .unwrap()
}

async fn mk(e: &impl Transact, name: &str) -> Result<()> {
    Account::new()
        .set(Account::name, name)
        .create()
        .on(e)
        .await?;
    Ok(())
}

/// The error as Rails prints it: `Class: message`.
fn err(e: &Error) -> String {
    match e {
        Error::Configuration(m) => format!("RuntimeError: {m}"),
        Error::TransactionIsolation(m) if m.starts_with("You need") => {
            format!("StandardError: {m}")
        }
        Error::TransactionIsolation(m) => format!("ActiveRecord::TransactionIsolationError: {m}"),
        other => format!("{other:?}"),
    }
}

fn boom() -> Error {
    Error::Configuration("boom".into())
}

/// T01 three levels of requires_new: the innermost fails, the middle and the outer commit.
async fn t01(db: &Db) -> Value {
    take_log();
    let mut inner_failed = false;
    db.transaction::<_, _, Error>(async |tx| {
        mk(tx, "t1a").await?;
        tx.transaction::<_, _, Error>(async |mid| {
            mk(mid, "t1b").await?;
            let r = mid
                .transaction::<_, (), Error>(async |inner| {
                    mk(inner, "t1c").await?;
                    Err(boom())
                })
                .await;
            inner_failed = r.is_err();
            Ok(())
        })
        .await
    })
    .await
    .unwrap();
    json!({"inner_failed": inner_failed, "log": take_log(),
           "a": exists(db, "t1a").await, "b": exists(db, "t1b").await, "c": exists(db, "t1c").await})
}

/// T02 a savepoint rolled back, then the outer raises: everything is gone, each record rolls back once.
async fn t02(db: &Db) -> Value {
    take_log();
    let r = db
        .transaction::<_, (), Error>(async |tx| {
            mk(tx, "t2a").await?;
            tx.transaction::<_, _, Error>(async |sp| {
                mk(sp, "t2b").await?;
                sp.set_rollback_only();
                Ok(())
            })
            .await?;
            mk(tx, "t2c").await?;
            Err(Error::Configuration("outer boom".into()))
        })
        .await;
    json!({"raised": r.is_err(), "log": take_log(),
           "a": exists(db, "t2a").await, "b": exists(db, "t2b").await, "c": exists(db, "t2c").await})
}

/// T03 `Rollback` is swallowed by the block that raised it; what the blocks return.
async fn t03(db: &Db) -> Value {
    take_log();
    let mut inner = json!("unset");
    let mut joined = json!("unset");
    let outer: &str = db
        .transaction::<_, _, Error>(async |tx| {
            mk(tx, "t3a").await?;
            // Rails `raise Rollback`: the savepoint rolls back and the block's value is nil. Here the
            // block returns `Error::RolledBack`, which the caller drops with `.ok()`.
            let r = tx
                .transaction::<_, &str, Error>(async |sp| {
                    mk(sp, "t3b").await?;
                    Err(Error::RolledBack)
                })
                .await;
            inner = json!(r.ok());
            mk(tx, "t3c").await?;
            joined = json!("joined_value");
            Ok("outer_value")
        })
        .await
        .unwrap();
    json!({"outer": outer, "inner": inner, "joined": joined, "log": take_log(),
           "a": exists(db, "t3a").await, "b": exists(db, "t3b").await, "c": exists(db, "t3c").await})
}

/// T04 isolation levels: the level the transaction sees; refused inside a transaction.
async fn t04(db: &Db) -> Value {
    let levels = [
        ("read_uncommitted", Isolation::ReadUncommitted),
        ("read_committed", Isolation::ReadCommitted),
        ("repeatable_read", Isolation::RepeatableRead),
        ("serializable", Isolation::Serializable),
    ];
    let mut seen = serde_json::Map::new();
    for (name, level) in levels {
        let v = db
            .transaction_with::<_, _, Error>(TxOptions::new().isolation(level), async |tx| {
                if db.dialect() == Dialect::Sqlite {
                    Account::query().count().on(tx).await?;
                    return Ok("ran".to_owned());
                }
                let (level,): (String,) =
                    raw::query("SELECT current_setting('transaction_isolation')")
                        .one()
                        .on(tx)
                        .await?;
                Ok(level)
            })
            .await
            .unwrap_or_else(|e| err(&e));
        seen.insert(name.to_owned(), json!(v));
    }
    let nested = db
        .transaction::<_, _, Error>(async |tx| {
            tx.transaction_with::<_, _, Error>(
                TxOptions::new().isolation(Isolation::Serializable),
                async |_sp| Ok(1),
            )
            .await
        })
        .await
        .map(|v| json!(v))
        .unwrap_or_else(|e| json!(err(&e)));
    json!({"seen": seen, "nested": nested})
}

async fn ledger(e: &impl Transact, delta: i32, memo: &str) -> Result<()> {
    Ledger::new()
        .set(Ledger::account_id, Id::new(1))
        .set(Ledger::delta, delta)
        .set(Ledger::memo, memo)
        .create()
        .on(e)
        .await?;
    Ok(())
}

async fn ledger_rows(_db: &Db, memos: &[&str]) -> usize {
    let mut n = 0;
    for m in memos {
        n += Ledger::filter(Ledger::memo.eq(*m)).count().await.unwrap() as usize;
    }
    n
}

/// T05 after_rollback that raises: the error reaches the caller.
async fn t05(db: &Db) -> Value {
    take_log();
    let r = db
        .transaction::<_, (), Error>(async |tx| {
            ledger(tx, 1, "raise_rollback").await?;
            ledger(tx, 2, "second").await?;
            tx.set_rollback_only();
            Ok(())
        })
        .await;
    let raised = r.err().map(|e| err(&e));
    json!({"raised": raised, "log": take_log(), "rows": ledger_rows(db, &["raise_rollback", "second"]).await})
}

/// T06 after_commit that raises: the transaction has committed, the error reaches the caller.
async fn t06(db: &Db) -> Value {
    take_log();
    let r = db
        .transaction::<_, (), Error>(async |tx| {
            ledger(tx, 3, "raise_commit").await?;
            ledger(tx, 4, "after").await?;
            Ok(())
        })
        .await;
    let raised = r.err().map(|e| err(&e));
    json!({"raised": raised, "log": take_log(), "rows": ledger_rows(db, &["raise_commit", "after"]).await})
}

/// T07 a transaction after every idle connection was dropped (`disconnect!`): the pool reconnects.
async fn t07(db: &Db) -> Value {
    db.flush_idle(0).await;
    let value = db
        .transaction::<_, _, Error>(async |tx| {
            mk(tx, "t7a").await?;
            Ok("ok")
        })
        .await
        .unwrap();
    db.flush_idle(0).await;
    json!({"value": value, "a": exists(db, "t7a").await, "count": Account::query().count().await.unwrap()})
}
