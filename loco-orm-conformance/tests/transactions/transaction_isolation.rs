//! `transaction_isolation_test.rb` (unit TO, D216, guide §116).
//!
//! `Tag.transaction(isolation: ..) { .. }` is `db.transaction_with(TxOptions::new()
//! .isolation(..), async |tx| ..)`; `Tag2` is the same table on a connection the block
//! cannot join. `Tag.lease_connection.current_transaction.isolation` is
//! `tx.isolation()`; `pool_transaction_isolation_level` is a handle that carries a default
//! (`db.with_default_isolation(..)`), and `ActiveRecord.with_transaction_isolation_level` is the
//! function of that name (D6203). Where Rails raises `TransactionIsolationError` for a level that does
//! not exist or for a pool's default set
//! inside an open transaction, the Rust program does not compile (ui probes). Where Rails'
//! `Tag2` and `Dog` use a pool of their own on the same database, so does the port
//! ([`Cx::second_pool`]): a statement named on the block's own pool joins the block, as in AR.
//!
//! A write through a handle that carries a default isolation level runs in a transaction at
//! that level (Rails' implicit transaction around `create!`); a handle without one sends a
//! single statement, as SPEC §12.10 says.

use loco_orm::{
    default_transaction_isolation_level, with_transaction_isolation_level, Isolation, TxOptions,
};
use loco_orm_conformance::ar::to::{begins_with, record};
use loco_orm_conformance::models::{Dog, Tag};
use loco_orm_conformance::prelude::*;

const NONE: &[&str] = &[];

fn level(isolation: Isolation) -> TxOptions {
    TxOptions::new().isolation(isolation)
}

/// `Tag.count`.
async fn tags(db: &impl Executor) -> Result<i64> {
    Tag::query().count().on(db).await
}

// ---- TransactionIsolationUnsupportedTest (SQLite) -------------------------------------

#[tokio::test]
async fn transaction_isolation__test_setting_the_isolation_level_raises_an_error() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    // `Tag.transaction(isolation: :serializable) { materialize_transactions }`.
    let result = cx
        .db()
        .transaction_with(level(Isolation::Serializable), async |tx| {
            tx.materialize().await
        })
        .await;
    check_err("L13", &result);
}

// ---- TransactionIsolationTest ---------------------------------------------------------

#[tokio::test]
async fn transaction_isolation__test_read_uncommitted() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    let db = cx.db();
    // `Tag2`: the same table on a connection of its own. `.on(db)` in the block would join it.
    let tag2 = db.acquire().await.unwrap();
    db.transaction_with(level(Isolation::ReadUncommitted), async |tx| {
        check("L54", &tags(tx).await?);
        Tag::new().create().on(&tag2).await?;
        check("L56", &tags(tx).await?);
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn transaction_isolation__test_read_committed() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    let db = cx.db();
    let tag2 = db.acquire().await.unwrap();
    db.transaction_with(level(Isolation::ReadCommitted), async |tx| {
        check("L64", &tags(tx).await?);
        // `Tag2.transaction { Tag2.create; Tag.count }`: another connection, not yet committed.
        // A `db.transaction` here would join this block.
        tag2.transaction(async |other| {
            Tag::new().create().on(other).await?;
            check("L68", &tags(tx).await?);
            Ok(())
        })
        .await?;
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    check("L72", &tags(db).await);
}

#[tokio::test]
async fn transaction_isolation__test_pool_transaction_isolation_level() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    check("L76", &cx.db().default_isolation());
    let events = record(cx.db());
    let scoped = cx
        .db()
        .with_default_isolation(Isolation::ReadCommitted)
        .unwrap();
    check("L84", &scoped.default_isolation());
    scoped
        .transaction::<_, _, Error>(async |tx| {
            Tag::new().set(Tag::name, "jon").create().on(tx).await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L298", &begins_with(&events, "READ COMMITTED"));
}

// `test_pool_transaction_isolation_level_cannot_be_set_within_open_transaction`: a
// transaction has no method that changes a default, so the state cannot be written: a
// compile-fail row (`tests/ui/transactions__..cannot_be_set_within_open_transaction.rs`).

#[tokio::test]
async fn transaction_isolation__test_pool_transaction_isolation_level_but_transaction_overrides_isolation(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    check("L102", &cx.db().default_isolation());
    let events = record(cx.db());
    let scoped = cx
        .db()
        .with_default_isolation(Isolation::ReadCommitted)
        .unwrap();
    check("L110", &scoped.default_isolation());
    scoped
        .transaction_with(level(Isolation::RepeatableRead), async |tx| {
            Tag::new().set(Tag::name, "jon").create().on(tx).await?;
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
    check("L298", &begins_with(&events, "REPEATABLE READ"));
}

#[tokio::test]
async fn transaction_isolation__test_with_transaction_isolation_level_explicit_transaction() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    check("L122", &default_transaction_isolation_level());
    // Tag's pool and Dog's pool (a pool of its own on the same database).
    let tag_pool = cx.db();
    let dog_pool = cx.second_pool().await;
    let events = record(tag_pool);
    let dog_events = record(&dog_pool);
    check("L129", &tag_pool.default_isolation());
    check("L130", &dog_pool.default_isolation());
    with_transaction_isolation_level(Isolation::ReadCommitted, async {
        check("L133", &default_transaction_isolation_level());
        tag_pool
            .transaction::<_, _, Error>(async |tx| {
                check("L135", &tag_pool.default_isolation());
                check("L136", &dog_pool.default_isolation());
                Tag::new().set(Tag::name, "jon").create().on(tx).await?;
                // The implicit transaction of the other pool takes the level too.
                Dog::new().create().on(&dog_pool).await?;
                Ok(())
            })
            .await
    })
    .await
    .unwrap();
    check("L144", &tag_pool.default_isolation());
    check("L145", &dog_pool.default_isolation());
    // Rails' notifications see both pools.
    check(
        "L298",
        &(begins_with(&events, "READ COMMITTED") + begins_with(&dog_events, "READ COMMITTED")),
    );
}

#[tokio::test]
async fn transaction_isolation__test_with_transaction_isolation_level_implicit_transaction() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    check("L150", &default_transaction_isolation_level());
    let dog_pool = cx.second_pool().await;
    let events = record(cx.db());
    let dog_events = record(&dog_pool);
    with_transaction_isolation_level(Isolation::ReadCommitted, async {
        check("L158", &default_transaction_isolation_level());
        // No block: each write runs in a transaction of its own at the level.
        let tag = Tag::new().set(Tag::name, "jon");
        tag.create().on(cx.db()).await?;
        Dog::new().create().on(&dog_pool).await
    })
    .await
    .unwrap();
    check(
        "L298",
        &(begins_with(&events, "READ COMMITTED") + begins_with(&dog_events, "READ COMMITTED")),
    );
}

#[tokio::test]
async fn transaction_isolation__test_with_transaction_isolation_level_cannot_be_set_within_open_transaction(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            let result = with_transaction_isolation_level(Isolation::RepeatableRead, async {
                let tag = Tag::new().set(Tag::name, "some tag");
                tag.create().on(tx).await
            })
            .await;
            check_err("L170", &result);
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn transaction_isolation__test_with_transaction_isolation_level_cannot_be_changed_within_the_block(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    let db = cx.db();
    db.transaction::<_, _, Error>(async |_| {
        let result = with_transaction_isolation_level(Isolation::RepeatableRead, async {
            // The block raises as it opens, so what is in it (and Rails' inner `assert_raises`) never runs.
            db.transaction::<_, _, Error>(async |tx| {
                with_transaction_isolation_level(Isolation::Serializable, async {
                    let tag = Tag::new().set(Tag::name, "some tag");
                    tag.create().on(tx).await
                })
                .await
            })
            .await
        })
        .await;
        check_err("L180", &result);
        Ok(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn transaction_isolation__test_with_transaction_isolation_level_but_transaction_overrides_isolation(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    check("L195", &default_transaction_isolation_level());
    let dog_pool = cx.second_pool().await;
    let events = record(&dog_pool);
    with_transaction_isolation_level(Isolation::ReadCommitted, async {
        check("L203", &default_transaction_isolation_level());
        dog_pool
            .transaction_with(level(Isolation::RepeatableRead), async |tx| {
                Dog::new().create().on(tx).await
            })
            .await
    })
    .await
    .unwrap();
    check("L298", &begins_with(&events, "REPEATABLE READ"));
}

#[tokio::test]
async fn transaction_isolation__test_specifying_the_same_isolation_level_should_not_raise_an_error()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    let inner = cx
        .db()
        .transaction_with(level(Isolation::ReadCommitted), async |tx| {
            Tag::new().create().on(tx).await?;
            // A block of the pool joins the one that is open.
            cx.db()
                .transaction_with(level(Isolation::ReadCommitted), async |joined| {
                    Tag::new().create().on(joined).await
                })
                .await
        })
        .await
        .unwrap();
    check("L215", &inner);
}

#[tokio::test]
async fn transaction_isolation__test_repeatable_read() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    let db = cx.db();
    let tag = Tag::new()
        .set(Tag::name, "jon")
        .create()
        .on(db)
        .await
        .unwrap();
    let tag2 = cx.second_pool().await;
    db.transaction_with(level(Isolation::RepeatableRead), async |tx| {
        Tag::find(tag.id).on(tx).await?;
        // `Tag2`: the same table through a pool of its own, which the block cannot join.
        let row = Tag::find(tag.id).on(&tag2).await?;
        row.change()
            .set(Tag::name, "emily")
            .update()
            .on(&tag2)
            .await?;
        let seen = Tag::find(tag.id).on(tx).await?;
        check("L236", &seen.name);
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
    let after = Tag::find(tag.id).on(db).await.unwrap();
    check("L240", &after.name);
}

#[tokio::test]
async fn transaction_isolation__test_serializable() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    let created = cx
        .db()
        .transaction_with(level(Isolation::Serializable), async |tx| {
            Tag::new().create().on(tx).await
        })
        .await
        .unwrap();
    check("L249", &created);
}

#[tokio::test]
async fn transaction_isolation__test_setting_isolation_when_joining_a_transaction_raises_an_error()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    cx.db()
        .transaction::<_, _, Error>(async |_| {
            // A block of the pool joins the one that is open: a level that one did not start with
            // cannot be applied.
            let result = cx
                .db()
                .transaction_with(level(Isolation::Serializable), async |_| Ok::<_, Error>(()))
                .await;
            check_err("L257", &result);
            Ok(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn transaction_isolation__test_setting_isolation_when_starting_a_nested_transaction_raises_error(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            // `requires_new: true`: a savepoint block inside a savepoint block.
            tx.transaction::<_, _, Error>(async |sp| {
                let result = sp
                    .transaction_with(level(Isolation::Serializable), async |_| Ok::<_, Error>(()))
                    .await;
                check_err("L265", &result);
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn transaction_isolation__test_current_transaction_isolation_returns_explicitly_set_isolation_level(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    cx.db()
        .transaction_with(level(Isolation::ReadCommitted), async |tx| {
            check("L277", &tx.isolation());
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn transaction_isolation__test_current_transaction_isolation_returns_parent_isolation_for_nested_transactions(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    cx.db()
        .transaction_with(level(Isolation::ReadCommitted), async |tx| {
            tx.transaction::<_, _, Error>(async |sp| {
                check("L284", &sp.isolation());
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn transaction_isolation__test_current_transaction_isolation_returns_nil_for_transactions_without_explicit_isolation(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            check("L291", &tx.isolation());
            Ok(())
        })
        .await
        .unwrap();
}

// ---- TransactionIsolationWithTransactionalTestsTest -----------------------------------
// The class runs inside the fixture transaction (`cx.tx()`), on which nothing ran yet: the block is
// a savepoint in it, and its level is taken for the whole transaction (D6204).

#[tokio::test]
async fn transaction_isolation__test_starting_a_transaction_with_isolation_does_not_raise_an_error()
{
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    // The `tags` row the earlier, committing tests of Rails' run leave behind: the ids of
    // the rows this test creates start after it.
    Tag::new().create().on(cx.db()).await.unwrap();
    let tx = cx.tx().await;
    let created = tx
        .transaction_with(level(Isolation::ReadCommitted), async |tx| {
            Tag::new().create().on(tx).await
        })
        .await
        .unwrap();
    check("L313", &created);
}

#[tokio::test]
async fn transaction_isolation__test_starting_a_transaction_with_isolation_sets_the_isolation_level(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    let tx = cx.tx().await;
    tx.transaction_with(level(Isolation::ReadCommitted), async |tx| {
        check("L322", &tx.isolation());
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn transaction_isolation__test_starting_a_transaction_with_a_different_isolation_level_raises_an_error(
) {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    let tx = cx.tx().await;
    tx.transaction_with(level(Isolation::ReadCommitted), async |tx| {
        Tag::new().create().on(tx).await?;
        let result = cx
            .db()
            .transaction_with(level(Isolation::RepeatableRead), async |joined| {
                Tag::new().create().on(joined).await
            })
            .await;
        check_err("L330", &result);
        Ok::<_, Error>(())
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn transaction_isolation__test_specifying_the_same_isolation_level_does_not_raise_an_error() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(NONE).await;
    // The `tags` row the earlier, committing tests of Rails' run leave behind: the ids of
    // the rows this test creates start after it.
    Tag::new().create().on(cx.db()).await.unwrap();
    let tx = cx.tx().await;
    let inner = tx
        .transaction_with(level(Isolation::ReadCommitted), async |tx| {
            Tag::new().create().on(tx).await?;
            // A block of the pool joins the one that is open.
            cx.db()
                .transaction_with(level(Isolation::ReadCommitted), async |joined| {
                    Tag::new().create().on(joined).await
                })
                .await
        })
        .await
        .unwrap();
    check("L339", &inner);
}

// `test_invalid_isolation_level_raises_TransactionIsolationError`: `Isolation` is a closed
// enum, `isolation(:unknown_level)` does not compile (ui probe).
