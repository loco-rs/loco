//! Workload steps. Each returns the JSON `value` the SPEC defines.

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
    ("X01", |db| Box::pin(x01(db))),
    ("X02", |db| Box::pin(x02(db))),
    ("X03", |db| Box::pin(x03(db))),
    ("X04", |db| Box::pin(x04(db))),
    ("X05", |db| Box::pin(x05(db))),
    ("X06", |db| Box::pin(x06(db))),
    ("X07", |db| Box::pin(x07(db))),
    ("X08", |db| Box::pin(x08(db))),
    ("X09", |db| Box::pin(x09(db))),
    ("X10", |db| Box::pin(x10(db))),
];

async fn exists(_db: &Db, name: &str) -> bool {
    Account::filter(Account::name.eq(name))
        .exists()
        .await
        .unwrap()
}

/// X01 `transaction` returns the block's value; `raise Rollback` makes it nil.
async fn x01(db: &Db) -> Value {
    let value: i32 = db
        .transaction::<_, _, Error>(async |_tx| Ok(42))
        .await
        .unwrap();
    db.transaction::<_, _, Error>(async |tx| {
        tx.set_rollback_only();
        Ok(())
    })
    .await
    .unwrap();
    json!({"value": value, "rollback_value": null})
}

/// X02 commit and rollback callbacks of a create.
async fn x02(db: &Db) -> Value {
    take_log();
    db.transaction::<_, _, Error>(async |tx| {
        Account::new()
            .set(Account::name, "n1")
            .create()
            .on(tx)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    let committed = take_log();
    db.transaction::<_, _, Error>(async |tx| {
        Account::new()
            .set(Account::name, "n2")
            .create()
            .on(tx)
            .await?;
        tx.set_rollback_only();
        Ok(())
    })
    .await
    .unwrap();
    let rolled = take_log();
    json!({"committed": committed, "rolled_back": rolled,
           "n1": exists(db, "n1").await, "n2": exists(db, "n2").await})
}

/// X03 `requires_new` inner failure: inner rolled back, outer commits.
async fn x03(db: &Db) -> Value {
    take_log();
    let mut inner_failed = false;
    db.transaction::<_, _, Error>(async |tx| {
        Account::new()
            .set(Account::name, "n3")
            .create()
            .on(tx)
            .await?;
        let inner = tx
            .transaction::<_, _, Error>(async |sp| {
                Account::new()
                    .set(Account::name, "n4")
                    .create()
                    .on(sp)
                    .await?;
                Err::<(), _>(Error::Configuration("boom".into()))
            })
            .await;
        inner_failed = inner.is_err();
        Ok(())
    })
    .await
    .unwrap();
    json!({"inner_failed": inner_failed, "log": take_log(),
           "n3": exists(db, "n3").await, "n4": exists(db, "n4").await})
}

/// X04 a joined inner block that raises `Rollback` is swallowed; both rows stay. (A joined
/// block is the caller's `tx` passed straight on: it has no rollback of its own.)
async fn x04(db: &Db) -> Value {
    take_log();
    db.transaction::<_, _, Error>(async |tx| {
        Account::new()
            .set(Account::name, "n5")
            .create()
            .on(tx)
            .await?;
        let joined = async |t: &Transaction<'_>| -> Result<()> {
            Account::new()
                .set(Account::name, "n6")
                .create()
                .on(t)
                .await?;
            Err(Error::RolledBack)
        };
        let _ = joined(tx).await;
        Ok(())
    })
    .await
    .unwrap();
    json!({"log": take_log(), "n5": exists(db, "n5").await, "n6": exists(db, "n6").await})
}

/// X05 `joinable: false` parent: the inner block opens a savepoint and `Rollback` undoes it.
async fn x05(db: &Db) -> Value {
    take_log();
    db.transaction_with::<_, _, Error>(TxOptions::new().joinable(false), async |tx| {
        Account::new()
            .set(Account::name, "n7")
            .create()
            .on(tx)
            .await?;
        tx.transaction::<_, _, Error>(async |sp| {
            Account::new()
                .set(Account::name, "n8")
                .create()
                .on(sp)
                .await?;
            sp.set_rollback_only();
            Ok(())
        })
        .await?;
        Ok(())
    })
    .await
    .unwrap();
    json!({"log": take_log(), "n7": exists(db, "n7").await, "n8": exists(db, "n8").await})
}

/// X06 commit callbacks run after the outermost commit, records in write order.
async fn x06(db: &Db) -> Value {
    take_log();
    db.transaction::<_, _, Error>(async |tx| {
        Account::new()
            .set(Account::name, "n9")
            .create()
            .on(tx)
            .await?;
        tx.transaction::<_, _, Error>(async |sp| {
            Account::new()
                .set(Account::name, "n10")
                .create()
                .on(sp)
                .await?;
            Ok(())
        })
        .await?;
        Account::new()
            .set(Account::name, "n11")
            .create()
            .on(tx)
            .await?;
        let seen_inside = take_log();
        assert!(seen_inside.is_empty(), "{seen_inside:?}");
        Ok(())
    })
    .await
    .unwrap();
    json!({"log": take_log()})
}

/// X07 `touch` inside a transaction runs the commit callbacks.
async fn x07(db: &Db) -> Value {
    take_log();
    db.transaction::<_, _, Error>(async |tx| {
        let a = Account::filter(Account::name.eq("a")).sole().on(tx).await?;
        a.touch().on(tx).await?;
        Ok(())
    })
    .await
    .unwrap();
    json!({"log": take_log()})
}

/// X08 an error leaves the block: everything rolls back and the error is the caller's.
async fn x08(db: &Db) -> Value {
    take_log();
    let out = db
        .transaction::<_, (), Error>(async |tx| {
            Account::new()
                .set(Account::name, "n12")
                .create()
                .on(tx)
                .await?;
            Err(Error::Configuration("boom".into()))
        })
        .await;
    json!({"raised": out.is_err(), "log": take_log(), "n12": exists(db, "n12").await})
}

/// X09 the isolation level seen inside the transaction (PostgreSQL only).
async fn x09(db: &Db) -> Value {
    if db.dialect() == Dialect::Sqlite {
        return json!("n/a");
    }
    let level: String = db
        .transaction_with::<_, _, Error>(
            TxOptions::new().isolation(Isolation::Serializable),
            async |tx| {
                let (level,): (String,) =
                    raw::query("SELECT current_setting('transaction_isolation')")
                        .one()
                        .on(tx)
                        .await?;
                Ok(level)
            },
        )
        .await
        .unwrap();
    json!(level)
}

/// X10 a destroy that is rolled back keeps the row.
async fn x10(db: &Db) -> Value {
    take_log();
    db.transaction::<_, _, Error>(async |tx| {
        let c = Account::filter(Account::name.eq("c")).sole().on(tx).await?;
        c.destroy().on(tx).await?;
        tx.set_rollback_only();
        Ok(())
    })
    .await
    .unwrap();
    json!({"log": take_log(), "c": exists(db, "c").await})
}
