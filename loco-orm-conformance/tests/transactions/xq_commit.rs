//! `transactions_test.rb` rows about the `COMMIT` statement (D3621): a block left early still
//! commits; a `COMMIT` that fails rolls the transaction back.
use loco_orm::Db;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_held, check_passes};
use loco_orm_conformance::prelude::*;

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
    Topic::find(Id::new(id), db)
        .await?
        .change()
        .approved(value)
        .update(db)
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
        return Ok(());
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
    let first = Topic::find(Id::new(topics::FIRST), cx.db()).await.unwrap();
    let second = Topic::find(Id::new(topics::SECOND), cx.db()).await.unwrap();
    check_held("L473", &["assert_predicate"], first.approved == Some(true));
    check_held("L474", &["refute_predicate"], second.approved != Some(true));
}

/// `Topic.transaction { materialize_transactions }` with `commit_db_transaction` stubbed to raise: the
/// `BEGIN` goes out once, the failing `COMMIT` raises, and the transaction is rolled back once. Here the
/// `COMMIT` fails for real: a deferred foreign key, which only the `COMMIT` reports.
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
        loco_orm::raw::execute(sql).run(cx.db()).await.unwrap();
    }
    let seen = record_statements(cx.db());
    let outcome = cx
        .db()
        .transaction::<_, _, Error>(async |tx| {
            loco_orm::raw::execute("INSERT INTO xq_cr_children (id, parent_id) VALUES (1, 99)")
                .run(tx)
                .await?;
            Ok(())
        })
        .await;
    check_held("L1044", &["assert_raises"], outcome.is_err());
    // L1049 (the stub's message `OH NOES`) has no counterpart: the failure is the database's own.
    check("L1041", &count(&seen, "BEGIN"));
    check("L1043", &count(&seen, "ROLLBACK"));
    for sql in ["DROP TABLE xq_cr_children", "DROP TABLE xq_cr_parents"] {
        loco_orm::raw::execute(sql).run(cx.db()).await.unwrap();
    }
}
