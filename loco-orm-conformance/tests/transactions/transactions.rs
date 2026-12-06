//! `transactions_test.rb`.
//!
//! Worked examples for transaction blocks. The Rails test runs inside the fixture
//! transaction, so `Topic.transaction do` is a savepoint of it: here `cx.tx()` is that
//! outer transaction and a block is `tx.transaction(..)`. A nested block without
//! `requires_new:` joins its parent in Rails, so a port reuses the parent's handle;
//! `requires_new: true` is another `transaction`. `raise` is an `Err` of the test's
//! own error type, and `raise ActiveRecord::Rollback` is `set_rollback_only`.
//!
//! The row a port reads after a block is a fresh `find`, never the stale local copy:
//! Rails' `@first.approved?` after a rollback reads the in-memory object, which has no
//! counterpart because a row never changes under its owner.

use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::prelude::*;

const FIXTURES: &[&str] = &[
    "topics",
    "developers",
    "authors",
    "author_addresses",
    "posts",
];

/// What `raise "Bad things!"` becomes: the block's own error next to the ORM's.
#[derive(Debug)]
enum Raised {
    Orm(#[allow(dead_code)] Error),
    Bad,
}

impl From<Error> for Raised {
    fn from(e: Error) -> Self {
        Self::Orm(e)
    }
}

/// `Topic.find(id).approved?`.
async fn approved(tx: &impl Primary, id: i64) -> Result<bool> {
    Ok(Topic::find(Id::new(id), tx).await?.approved == Some(true))
}

/// `topic.approved = value; topic.save`.
async fn set_approved(tx: &impl Primary, id: i64, value: bool) -> Result<Topic> {
    Topic::find(Id::new(id), tx)
        .await?
        .change()
        .approved(value)
        .update(tx)
        .await
}

/// `@first.approved = true; @second.approved = false; save both`: the body most tests share.
/// It answers the two rows `save` stored: Rails' `@first` and `@second` afterwards.
async fn approve_first_unapprove_second(tx: &impl Primary) -> Result<(Topic, Topic)> {
    let first = set_approved(tx, topics::FIRST, true).await?;
    let second = set_approved(tx, topics::SECOND, false).await?;
    Ok((first, second))
}

#[tokio::test]
async fn transactions__test_successful() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _block = tx
        .transaction(async |sp| approve_first_unapprove_second(sp).await)
        .await;
    check("L426", &approved(&tx, topics::FIRST).await);
    check("L427", &approved(&tx, topics::SECOND).await.map(|a| !a));
}

#[tokio::test]
async fn transactions__test_successful_with_instance_method() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@first.transaction do` is the class-level block: a transaction is not the row's.
    let _block = tx
        .transaction(async |sp| approve_first_unapprove_second(sp).await)
        .await;
    check("L583", &approved(&tx, topics::FIRST).await);
    check("L584", &approved(&tx, topics::SECOND).await.map(|a| !a));
}

#[tokio::test]
async fn transactions__test_failing_on_exception() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut kept = None;
    let _block: Result<(), Raised> = tx
        .transaction(async |sp| {
            kept = Some(approve_first_unapprove_second(sp).await?);
            Err(Raised::Bad)
        })
        .await;
    // `@first` and `@second` still hold their change after the rollback: here, the rows
    // the saves returned. The stored rows are back to the fixtures.
    let (first, second) = kept.unwrap();
    check("L600", &(first.approved == Some(true)));
    check("L601", &(second.approved != Some(true)));
    check("L603", &approved(&tx, topics::FIRST).await.map(|a| !a));
    check("L604", &approved(&tx, topics::SECOND).await);
}

#[tokio::test]
async fn transactions__test_nested_explicit_transactions() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.transaction { Topic.transaction { .. } }`: the inner block joins the outer,
    // so it is the same handle and no second savepoint is opened.
    let _block = tx
        .transaction(async |outer| approve_first_unapprove_second(outer).await)
        .await;
    check("L779", &approved(&tx, topics::FIRST).await);
    // `assert_not` records the value itself, not its negation.
    check("L780", &approved(&tx, topics::SECOND).await);
}

#[tokio::test]
async fn transactions__test_manually_rolling_back_a_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `raise ActiveRecord::Rollback`: the block ends normally and nothing is kept.
    let mut kept = None;
    let _block = tx
        .transaction::<_, _, loco_orm::Error>(async |sp| {
            kept = Some(approve_first_unapprove_second(sp).await?);
            sp.set_rollback_only();
            Ok(())
        })
        .await;
    let (first, second) = kept.unwrap();
    check("L863", &(first.approved == Some(true)));
    check("L864", &(second.approved == Some(true)));
    check("L866", &approved(&tx, topics::FIRST).await);
    check("L867", &approved(&tx, topics::SECOND).await);
}

#[tokio::test]
async fn transactions__test_force_savepoint_in_nested_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _outer: Result<(), Raised> = tx
        .transaction(async |outer| {
            approve_first_unapprove_second(outer).await?;
            // `requires_new: true`, then `raise`: only the inner savepoint rolls back.
            let inner: Result<(), Raised> = outer
                .transaction(async |inner| {
                    set_approved(inner, topics::FIRST, false).await?;
                    Err(Raised::Bad)
                })
                .await;
            let _ = inner;
            Ok(())
        })
        .await;
    check("L894", &approved(&tx, topics::FIRST).await);
    check("L895", &approved(&tx, topics::SECOND).await.map(|a| !a));
}

#[tokio::test]
async fn transactions__test_no_savepoint_in_nested_transaction_without_force() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // Without `requires_new:` the inner block has no savepoint of its own, so its
    // `raise` rolls nothing back: the `rescue` sits inside the outer block, which
    // commits both writes, the inner one included.
    let _outer: Result<(), Raised> = tx
        .transaction(async |outer| {
            approve_first_unapprove_second(outer).await?;
            let inner: Result<(), Raised> = async {
                set_approved(outer, topics::FIRST, false).await?;
                Err(Raised::Bad)
            }
            .await;
            let _ = inner;
            Ok(())
        })
        .await;
    check("L936", &approved(&tx, topics::FIRST).await.map(|a| !a));
    check("L937", &approved(&tx, topics::SECOND).await.map(|a| !a));
}

async fn write_content(tx: &impl Primary, content: &str) -> Result<()> {
    Topic::find(Id::new(topics::FIRST), tx)
        .await?
        .change()
        .content(content)
        .update(tx)
        .await?;
    Ok(())
}

async fn read_content(tx: &impl Primary) -> Result<Option<String>> {
    Ok(Topic::find(Id::new(topics::FIRST), tx).await?.content)
}

#[tokio::test]
async fn transactions__test_many_savepoints() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let mut seen: (Option<String>, Option<String>, Option<String>) = (None, None, None);
    // Four nested `requires_new: true` blocks; each failing one rolls back only itself.
    let outer: Result<(), Raised> = tx
        .transaction(async |l1| {
            write_content(l1, "One").await?;
            let l2: Result<(), Raised> = l1
                .transaction(async |l2| {
                    write_content(l2, "Two").await?;
                    let l3: Result<(), Raised> = l2
                        .transaction(async |l3| {
                            write_content(l3, "Three").await?;
                            let l4: Result<(), Raised> = l3
                                .transaction(async |l4| {
                                    write_content(l4, "Four").await?;
                                    Err(Raised::Bad)
                                })
                                .await;
                            let _ = l4;
                            seen.2 = read_content(l3).await?;
                            Err(Raised::Bad)
                        })
                        .await;
                    let _ = l3;
                    seen.1 = read_content(l2).await?;
                    Err(Raised::Bad)
                })
                .await;
            let _ = l2;
            seen.0 = read_content(l1).await?;
            Ok(())
        })
        .await;
    let _ = outer;
    check("L979", &seen.0);
    check("L980", &seen.1);
    check("L981", &seen.2);
}

#[tokio::test]
async fn transactions__test_using_named_savepoints() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `create_savepoint("first")`, `rollback_to_savepoint`, `release_savepoint`: a named
    // `Savepoint` guard, rolled back to without ending it, then released.
    let block = tx
        .transaction::<_, _, loco_orm::Error>(async |sp| {
            set_approved(sp, topics::FIRST, true).await?;
            let first = sp.savepoint("first").await?;
            set_approved(&first, topics::FIRST, false).await?;
            first.rollback_to().await?;
            check("L993", &approved(sp, topics::FIRST).await);
            set_approved(&first, topics::FIRST, false).await?;
            first.release().await?;
            check("L998", &approved(sp, topics::FIRST).await.map(|a| !a));
            Ok(())
        })
        .await;
    block.unwrap();
}

/// `ActiveRecord.after_all_transactions_commit` with nothing open is just a call: there is
/// no ambient connection to ask whether a transaction is open.
fn called_by(
    counter: &std::sync::Arc<std::sync::atomic::AtomicUsize>,
) -> impl FnOnce() + Send + 'static {
    let counter = std::sync::Arc::clone(counter);
    move || {
        counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

fn seen(counter: &std::sync::atomic::AtomicUsize) -> usize {
    counter.load(std::sync::atomic::Ordering::SeqCst)
}

/// The no-transaction calls (`L41`, `L44`) and the commit, nested and rollback blocks;
/// `invalidate!` on the internal transaction (`L75`, `L77`) has no counterpart.
#[tokio::test]
async fn transactions__test_after_all_transactions_commit() {
    use std::sync::{atomic::AtomicUsize, Arc};
    let cx = Cx::isolated(FIXTURES).await;
    let called = Arc::new(AtomicUsize::new(0));
    called_by(&called)();
    check("L41", &seen(&called));
    called_by(&called)();
    check("L44", &seen(&called));

    called.store(0, std::sync::atomic::Ordering::SeqCst);
    let (mut inside, mut nested, mut after_nested) = (0, 0, 0);
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            tx.after_commit(called_by(&called));
            inside = seen(&called);
            Ok(())
        })
        .await
        .unwrap();
    check("L49", &inside);
    check("L51", &seen(&called));

    called.store(0, std::sync::atomic::Ordering::SeqCst);
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            tx.transaction(async |sp| {
                sp.after_commit(called_by(&called));
                nested = seen(&called);
                Ok(())
            })
            .await?;
            after_nested = seen(&called);
            Ok(())
        })
        .await
        .unwrap();
    check("L57", &nested);
    check("L59", &after_nested);
    check("L61", &seen(&called));

    called.store(0, std::sync::atomic::Ordering::SeqCst);
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            tx.after_commit(called_by(&called));
            inside = seen(&called);
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap();
    check("L66", &inside);
    check("L69", &seen(&called));
}

#[tokio::test]
async fn transactions__test_force_savepoint_on_instance() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `@second.transaction(requires_new: true)` is a savepoint like `Topic.transaction`: the
    // transaction is not on the instance in loco-orm, so the port opens it on the outer one.
    let _outer: Result<(), Raised> = tx
        .transaction(async |outer| {
            approve_first_unapprove_second(outer).await?;
            let inner: Result<(), Raised> = outer
                .transaction(async |inner| {
                    set_approved(inner, topics::FIRST, false).await?;
                    Err(Raised::Bad)
                })
                .await;
            let _ = inner;
            Ok(())
        })
        .await;
    check("L915", &approved(&tx, topics::FIRST).await);
    check("L916", &approved(&tx, topics::SECOND).await.map(|a| !a));
}
