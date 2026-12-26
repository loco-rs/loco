//! `transactions_test.rb` rows about the `COMMIT` statement (D3621): a block left early still
//! commits; a `COMMIT` that fails rolls the transaction back.
use loco_orm::exec::TxStep;
use loco_orm::Db;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_held, check_passes, Dialect};
use loco_orm_conformance::prelude::*;
use std::future::Future as _;

const FIXTURES: &[&str] = &["topics"];

/// Every statement the pool sends from now on, transaction control included.
fn record_statements(db: &Db) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = std::sync::Arc::clone(&seen);
    db.on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event.sql().trim().to_uppercase());
    });
    seen
}

fn count(seen: &std::sync::Mutex<Vec<String>>, word: &str) -> usize {
    seen.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .filter(|s| s.starts_with(word))
        .count()
}

async fn approve(db: &impl Primary, id: i64, value: bool) -> Result<()> {
    Topic::find(Id::new(id))
        .on(db)
        .await?
        .change()
        .set(Topic::approved, value)
        .update()
        .on(db)
        .await?;
    Ok(())
}

/// `transaction_with_shallow_return`: the inner block's work is written, then the outer block is left early
/// (`return`): the outer transaction still commits.
async fn transaction_with_shallow_return(db: &Db) -> Result<()> {
    db.transaction::<_, _, Error>(async |tx| {
        tx.transaction::<_, _, Error>(async |sp| {
            approve(sp, topics::FIRST, true).await?;
            approve(sp, topics::SECOND, false).await?;
            Ok(())
        })
        .await?;
        Ok(())
    })
    .await
}

#[tokio::test]
async fn transactions__test_successful_with_return_outside_inner_transaction() {
    // The `COMMIT` is the real one: the fixtures are committed, not held in a test transaction.
    let cx = Cx::isolated(FIXTURES).await;
    // The second topic starts approved, so the unapproving is a real change.
    approve(cx.db(), topics::SECOND, true).await.unwrap();
    let seen = record_statements(cx.db());
    transaction_with_shallow_return(cx.db()).await.unwrap();
    check_passes("L471", count(&seen, "COMMIT") >= 1);
    let first = Topic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    let second = Topic::find(Id::new(topics::SECOND))
        .on(cx.db())
        .await
        .unwrap();
    check_held("L473", &["assert_predicate"], first.approved == Some(true));
    check_held("L474", &["refute_predicate"], second.approved != Some(true));
}

/// `Topic.transaction { materialize_transactions }` with `commit_db_transaction` stubbed to raise: the
/// `BEGIN` goes out once, the failing `COMMIT` raises, and the transaction is rolled back once. The
/// statements are those of a `COMMIT` that fails for real (a deferred foreign key, which only the
/// `COMMIT` reports); the message is the one of a `COMMIT` armed to fail.
#[tokio::test]
async fn transactions__test_rollback_when_commit_raises() {
    let cx = Cx::isolated(FIXTURES).await;
    for sql in [
        "DROP TABLE IF EXISTS xq_cr_children",
        "DROP TABLE IF EXISTS xq_cr_parents",
        "CREATE TABLE xq_cr_parents (id INTEGER PRIMARY KEY)",
        "CREATE TABLE xq_cr_children (id INTEGER PRIMARY KEY, parent_id INTEGER NOT NULL \
         REFERENCES xq_cr_parents(id) DEFERRABLE INITIALLY DEFERRED)",
    ] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    let seen = record_statements(cx.db());
    let outcome = cx
        .db()
        .transaction::<_, _, Error>(async |tx| {
            loco_orm::raw::execute("INSERT INTO xq_cr_children (id, parent_id) VALUES (1, 99)")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    let (begun, rolled_back) = (count(&seen, "BEGIN"), count(&seen, "ROLLBACK"));
    for sql in ["DROP TABLE xq_cr_children", "DROP TABLE xq_cr_parents"] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    cx.db().fail_next_tx(TxStep::Commit, "OH NOES");
    let armed = cx
        .db()
        .transaction::<_, _, Error>(async |tx| tx.materialize().await)
        .await;
    check_held(
        "L1044",
        &["assert_raises"],
        outcome.is_err() && armed.is_err(),
    );
    check("L1049", &message(&armed));
    check("L1041", &begun);
    check("L1043", &rolled_back);
}

// ---- a failing BEGIN / COMMIT / ROLLBACK (Rails stubs the connection's `*_db_transaction`) ----

/// Whether the pool slot is still one of the pool's connections (Rails `connection_pool.connections.include?`).
fn in_pool(db: &Db, slot: u64) -> bool {
    db.connection_pool()
        .connections()
        .iter()
        .any(|c| c.id == slot)
}

/// `topic.update(title: ..)` inside a transaction that is then rolled back (`raise ActiveRecord::Rollback`).
async fn update_then_roll_back(db: &Db, title: &str) -> Result<()> {
    db.transaction::<_, _, Error>(async |tx| {
        approve_title(tx, title).await?;
        tx.set_rollback_only();
        Ok(())
    })
    .await
}

async fn approve_title(db: &impl Primary, title: &str) -> Result<()> {
    Topic::find(Id::new(topics::FIFTH))
        .on(db)
        .await?
        .change()
        .set(Topic::title, Some(title.to_owned()))
        .update()
        .on(db)
        .await?;
    Ok(())
}

/// The message of the failure the fault raised.
fn message<T>(outcome: &Result<T>) -> Option<String> {
    match outcome {
        Err(Error::Configuration(m)) => Some(m.clone()),
        _ => None,
    }
}

async fn fifth_title(db: &Db) -> Option<String> {
    Topic::find(Id::new(topics::FIFTH))
        .on(db)
        .await
        .unwrap()
        .title
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_even_with_raise_during_rollback_removes_from_pool(
) {
    let cx = Cx::isolated_file(FIXTURES).await;
    cx.db().fail_next_tx(TxStep::Rollback, "rollback failed");
    let _ = update_then_roll_back(cx.db(), "Rails is broken").await;
    let slot = cx.db().tx_fault_fired(TxStep::Rollback).await;
    // `assert_not connection.active?` and `assert_not pool.connections.include?(connection)`.
    check_held("L245", &["refute"], !in_pool(cx.db(), slot));
    check_held("L246", &["refute"], !in_pool(cx.db(), slot));
}

#[tokio::test]
async fn transactions__test_rollback_dirty_changes_even_with_raise_during_rollback_doesnt_commit_transaction(
) {
    let cx = Cx::isolated_file(FIXTURES).await;
    cx.db().fail_next_tx(TxStep::Rollback, "rollback failed");
    let _ = update_then_roll_back(cx.db(), "Rails is broken").await;
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            Topic::find(Id::new(topics::FIFTH))
                .on(tx)
                .await?
                .change()
                .set(Topic::content, Some("Ruby on Rails - modified".to_owned()))
                .update()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L268", &fifth_title(cx.db()).await);
}

#[tokio::test]
async fn transactions__test_connection_removed_from_pool_when_commit_raises_and_rollback_raises() {
    let cx = Cx::isolated_file(FIXTURES).await;
    cx.db().fail_next_tx(TxStep::Commit, "commit failed");
    cx.db().fail_next_tx(TxStep::Rollback, "rollback failed");
    let outcome = cx
        .db()
        .transaction::<_, _, Error>(async |tx| approve_title(tx, "Updated title").await)
        .await;
    let slot = cx.db().tx_fault_fired(TxStep::Rollback).await;
    check_held("L279", &["assert_raises"], outcome.is_err());
    check("L288", &message(&outcome));
    check_held("L289", &["refute"], !in_pool(cx.db(), slot));
    check_held("L290", &["refute"], !in_pool(cx.db(), slot));
    check("L291", &fifth_title(cx.db()).await);
}

#[tokio::test]
async fn transactions__test_connection_removed_from_pool_when_begin_raises_after_successfully_beginning_a_transaction(
) {
    let cx = Cx::isolated_file(FIXTURES).await;
    // `connection.disable_lazy_transactions!`: the BEGIN goes out before the first write.
    let _ = cx.db().raw_connection();
    cx.db().fail_next_tx(TxStep::Begin, "begin failed");
    let outcome = cx.db().transaction::<_, _, Error>(async |_| Ok(())).await;
    let slot = cx.db().tx_fault_fired(TxStep::Begin).await;
    check_held("L302", &["assert_raises"], outcome.is_err());
    check("L307", &message(&outcome));
    check_held("L308", &["refute"], !in_pool(cx.db(), slot));
    check_held("L309", &["refute"], !in_pool(cx.db(), slot));
    cx.db().enable_lazy_transactions();
}

/// The thread that is in `BEGIN` is killed: here the task's future is dropped while the `BEGIN` waits for its answer.
#[tokio::test]
async fn transactions__test_connection_removed_from_pool_when_thread_killed_in_begin_after_successfully_beginning_a_transaction(
) {
    let cx = Cx::isolated_file(FIXTURES).await;
    // `connection.disable_lazy_transactions!`
    let _ = cx.db().raw_connection();
    let used = || {
        let connections = cx.db().connection_pool().connections();
        let used = connections.iter().filter(|c| c.in_use).map(|c| c.id);
        used.collect::<Vec<_>>()
    };
    // Another transaction has the write lock of SQLite, so the `BEGIN` below waits for its answer. Without it SQLite
    // can answer each `BEGIN` before the block is dropped, and the loop has no end. It reads before it writes: a
    // writer that has read is not in the pool's queue of writers, where the block would wait before its `BEGIN`.
    // The connection for the block is open before, so the first thing the block waits for is its `BEGIN`.
    let open = cx.db().acquire().await.expect("a connection");
    let writer = cx
        .db()
        .begin_with(loco_orm::exec::TxOptions::new().deferred())
        .await
        .expect("begin");
    approve_title(&writer, "locked").await.expect("update");
    drop(open);
    while used().len() > 1 {
        tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    }
    let lock = used();
    let held = || used().into_iter().find(|id| !lock.contains(id));
    // Its body runs once the `BEGIN` is answered, and never ends. The poll that takes the connection also sends
    // the `BEGIN`; when the answer is there at once, the block is past it and another one is started.
    let slot = loop {
        while held().is_some() {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
        let began = std::cell::Cell::new(false);
        let mut block = Box::pin(cx.db().transaction::<_, (), Error>(async |_| {
            began.set(true);
            std::future::pending().await
        }));
        let slot = loop {
            std::future::poll_fn(|context| {
                std::task::Poll::Ready(block.as_mut().poll(context).is_ready())
            })
            .await;
            if let Some(slot) = held() {
                break slot;
            }
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        };
        drop(block);
        if !began.get() {
            break slot;
        }
    };
    writer.rollback().await.expect("rollback");
    for _ in 0..200 {
        if !in_pool(cx.db(), slot) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    // `assert_not connection.active?` and `assert_not pool.connections.include?(connection)`.
    check_held("L331", &["refute"], !in_pool(cx.db(), slot));
    check_held("L332", &["refute"], !in_pool(cx.db(), slot));
    cx.db().enable_lazy_transactions();
}
