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

use loco_orm::migrate::{Change, Migrations, Migrator, Schema};
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::{check_held, unchecked};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::schema::b::Book;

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
    Ok(Topic::find(Id::new(id)).on(tx).await?.approved == Some(true))
}

/// `topic.approved = value; topic.save`.
async fn set_approved(tx: &impl Primary, id: i64, value: bool) -> Result<Topic> {
    Topic::find(Id::new(id))
        .on(tx)
        .await?
        .change()
        .set(Topic::approved, value)
        .update()
        .on(tx)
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
    Topic::find(Id::new(topics::FIRST))
        .on(tx)
        .await?
        .change()
        .set(Topic::content, content)
        .update()
        .on(tx)
        .await?;
    Ok(())
}

async fn read_content(tx: &impl Primary) -> Result<Option<String>> {
    Ok(Topic::find(Id::new(topics::FIRST)).on(tx).await?.content)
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

/// `{ called += 1 }`.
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

#[tokio::test]
async fn transactions__test_after_all_transactions_commit() {
    use std::sync::{atomic::AtomicUsize, Arc};
    let cx = Cx::isolated(FIXTURES).await;
    let called = Arc::new(AtomicUsize::new(0));
    cx.db().after_commit(called_by(&called));
    check("L41", &seen(&called));
    cx.db().after_commit(called_by(&called));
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
            tx.transaction::<_, _, loco_orm::Error>(async |sp| {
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
    for key in ["L75", "L77"] {
        unchecked(
            key,
            &["assert_equal"],
            "invalidate! of the internal transaction: a port cannot invalidate an open one",
        );
    }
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

// ---- unit TX (D192) -------------------------------------------------------------------------

use loco_orm_conformance::ar::tx::{self, Act, Plan, TxTopic};
use loco_orm_conformance::models::Developer;

/// `@first = Topic.find(1)` with the per-instance callbacks of `transactions_test.rb`.
async fn hooked_first(tx: &impl Primary) -> TxTopic {
    TxTopic::find(Id::new(topics::FIRST)).on(tx).await.unwrap()
}

/// Every statement the pool sends from now on, transaction control included
/// (`assert_queries_match(.., include_schema:)` sees `BEGIN` and `COMMIT` too).
fn record_statements(db: &Db) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = std::sync::Arc::clone(&seen);
    db.on_statement(move |event| {
        sink.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(event.sql().trim().to_owned());
    });
    seen
}

/// `assert_queries_match(pattern)`: Rails records `nil` when a statement matches.
#[allow(
    clippy::significant_drop_tightening,
    reason = "the guard is held for the whole helper on purpose; test code"
)]
fn matched(seen: &std::sync::Mutex<Vec<String>>, patterns: &[&str]) -> Option<String> {
    let seen = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let hit = seen.iter().any(|s| {
        let s = s.to_lowercase();
        patterns.iter().any(|p| s.contains(&p.to_lowercase()))
    });
    (!hit).then(|| format!("no statement matched {patterns:?}: {seen:?}"))
}

/// The message of the `RuntimeError` a callback raised.
fn raised_message(result: &Result<TxTopic>) -> Option<String> {
    match result {
        Err(Error::Configuration(message)) => Some(message.clone()),
        _ => None,
    }
}

#[tokio::test]
async fn transactions__test_transaction_after_commit_callback() {
    use std::sync::{atomic::AtomicUsize, Arc};
    let cx = Cx::isolated(FIXTURES).await;
    let called = Arc::new(AtomicUsize::new(0));
    let reset = || called.store(0, std::sync::atomic::Ordering::SeqCst);
    // `Topic.current_transaction.after_commit { .. }` with no transaction open runs at once.
    cx.db().after_commit(called_by(&called));
    check("L95", &seen(&called));
    cx.db().after_commit(called_by(&called));
    check("L98", &seen(&called));

    reset();
    let (mut inside, mut nested_inside, mut after_nested) = (0, 0, 0);
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.after_commit(called_by(&called));
            inside = seen(&called);
            Ok(())
        })
        .await
        .unwrap();
    check("L103", &inside);
    check("L105", &seen(&called));

    reset();
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.transaction::<_, _, loco_orm::Error>(async |sp| {
                sp.after_commit(called_by(&called));
                nested_inside = seen(&called);
                Ok(())
            })
            .await?;
            after_nested = seen(&called);
            Ok(())
        })
        .await
        .unwrap();
    check("L111", &nested_inside);
    check("L113", &after_nested);
    check("L115", &seen(&called));

    reset();
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.after_commit(called_by(&called));
            inside = seen(&called);
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap();
    check("L120", &inside);
    check("L123", &seen(&called));

    // `ARUnit2Model.transaction { Topic.transaction { .. } }`: `ARUnit2Model` is another
    // database, so `Topic`'s block is a transaction of its own and commits when it ends,
    // while the outer one is still open: the outer block here is a transaction of a second
    // database.
    reset();
    let other = Db::connect("sqlite::memory:").await.unwrap();
    let (mut inside_topic, mut after_inner) = (0, 0);
    other
        .transaction::<_, _, Error>(async |_| {
            cx.db()
                .transaction::<_, _, Error>(async |tx| {
                    tx.after_commit(called_by(&called));
                    inside_topic = seen(&called);
                    Ok(())
                })
                .await?;
            after_inner = seen(&called);
            Ok(())
        })
        .await
        .unwrap();
    check("L129", &inside_topic);
    check("L131", &after_inner);
    check("L133", &seen(&called));
    unchecked(
        "L139",
        &["assert_raises"],
        "commit consumes the transaction: no callback can be registered on a finished one",
    );
}

#[tokio::test]
async fn transactions__test_throw_from_transaction_commits() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `throw :not_an_error` leaves the block without raising: the transaction commits what
    // was written. The early `return Ok` is the throw; the dead code after it is not written.
    let block = tx
        .transaction::<_, _, Error>(async |sp| {
            check("L518", &approved(sp, topics::FIRST).await.map(|a| !a));
            set_approved(sp, topics::FIRST, true).await?;
            Ok(())
        })
        .await;
    block.unwrap();
    check("L528", &approved(&tx, topics::FIRST).await);
    check("L529", &approved(&tx, topics::SECOND).await);
}

#[tokio::test]
async fn transactions__test_raising_exception_in_callback_rollbacks_in_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx::arm(Plan {
        raise_after_save: Some("Make the transaction rollback"),
        ..Plan::default()
    });
    let first = hooked_first(&tx).await;
    // `@first.save`: the save's own transaction is a savepoint of the test's (the block).
    let saved = tx
        .transaction::<_, _, Error>(async |sp| {
            first
                .change()
                .set(TxTopic::approved, true)
                .update()
                .on(sp)
                .await
        })
        .await;
    check_err("L613", &saved);
    check("L614", &raised_message(&saved));
    check("L615", &approved(&tx, topics::FIRST).await.map(|a| !a));
}

#[tokio::test]
async fn transactions__test_rolling_back_in_a_callback_rollbacks_before_save() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    tx::arm(Plan {
        rollback_before_save: true,
        rollback: vec![(None, Act::Push)],
        ..Plan::default()
    });
    let first = hooked_first(&tx).await;
    check("L622", &(first.approved != Some(true)));
    // `Topic.transaction { @first.approved = true; @first.save! }`: the callback's
    // `raise ActiveRecord::Rollback` ends the block quietly and nothing is written.
    let block = tx
        .transaction::<_, _, Error>(async |sp| {
            first
                .change()
                .set(TxTopic::approved, true)
                .update()
                .on(sp)
                .await?;
            Ok(())
        })
        .await;
    match block {
        Err(Error::RolledBack) => {}
        other => panic!("the callback's Rollback ends the block: {other:?}"),
    }
    // `assert_not_called(@first, :rolledback!)`: the record never reached a statement, so
    // no rollback callback ran for it.
    // The log is empty with or without the rollback callback being armed for every record, so
    // a zero says no `after_rollback` ran; the armed `Act::Push` is what would have shown one.
    check("L624", &tx::take_log().len());
    check("L630", &approved(&tx, topics::FIRST).await.map(|a| !a));
}

#[tokio::test]
async fn transactions__test_releasing_named_savepoints() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let block = tx
        .transaction::<_, _, Error>(async |sp| {
            let another = sp.savepoint("another").await?;
            another.release().await?;
            // The typed guard is consumed by `release`, so a second `release_savepoint` is
            // the statement itself: the database no longer knows the name.
            let again = loco_orm::raw::execute("RELEASE SAVEPOINT another")
                .run()
                .on(sp)
                .await;
            check_err("L1010", &again);
            // The failed statement leaves a PostgreSQL transaction aborted: the block ends by
            // rolling back, as the test's own transaction does when it is rolled back.
            sp.set_rollback_only();
            Ok(())
        })
        .await;
    block.unwrap();
}

#[tokio::test]
async fn transactions__test_rollback_when_thread_killed() {
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db().clone();
    let (sent, mut received) = tokio::sync::mpsc::channel::<(TxTopic, Option<bool>)>(1);
    // `Thread.new { Topic.transaction { save the first; queue.push; sleep; save the second } }`,
    // killed while the block sleeps: the task is aborted with the transaction open, which rolls it back.
    let task = tokio::spawn(async move {
        let tx = db.begin().await.unwrap();
        let first = hooked_first(&tx)
            .await
            .change()
            .set(TxTopic::approved, true)
            .update()
            .on(&tx)
            .await
            .unwrap();
        let second = TxTopic::find(Id::new(topics::SECOND))
            .on(&tx)
            .await
            .unwrap()
            .change()
            .set(TxTopic::approved, false);
        let approved = second.attribute(TxTopic::approved);
        sent.send((first, approved)).await.unwrap();
        std::future::pending::<()>().await;
        second.update().on(&tx).await.unwrap();
        tx.commit().await.unwrap();
    });
    let (first, second) = received.recv().await.unwrap();
    task.abort();
    drop(task.await);
    check("L1089", &(first.approved == Some(true)));
    check("L1090", &(second == Some(true)));
    check("L1092", &approved(cx.db(), topics::FIRST).await);
    check("L1093", &approved(cx.db(), topics::SECOND).await);
}

#[tokio::test]
async fn transactions__test_rollback_on_composite_key_model() {
    use loco_orm_conformance::models::CpkBook;
    let cx = Cx::new(&["cpk_books"]).await;
    let tx = cx.tx().await;
    CpkBook::new()
        .set(CpkBook::author_id, 1)
        .set(CpkBook::id, 3)
        .set(CpkBook::title, "Charlotte's Web")
        .create()
        .on(&tx)
        .await
        .unwrap();
    // `Cpk::Book.new(id: [1, 3])` saved inside a transaction block.
    let block: Result<CpkBook, Error> = tx
        .transaction(async |sp| {
            CpkBook::new()
                .set(CpkBook::author_id, 1)
                .set(CpkBook::id, 3)
                .create()
                .on(sp)
                .await
        })
        .await;
    check_err("L1208", &block);
}

/// `connection.add_column("topics", "stuff", :string)`, in a transaction (`true`) or outside one.
struct AddStuff(bool);

impl Change for AddStuff {
    fn change(&self, s: &mut Schema) {
        s.add_column("topics", "stuff", |c| {
            c.string().null();
        });
    }
    fn transactional(&self) -> bool {
        self.0
    }
}

/// `connection.remove_column("topics", "stuff")`, outside a transaction.
struct RemoveStuff;

impl Change for RemoveStuff {
    fn change(&self, s: &mut Schema) {
        s.remove_column("topics", "stuff");
    }
    fn transactional(&self) -> bool {
        false
    }
}

#[tokio::test]
async fn transactions__test_sqlite_add_column_in_transaction() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let columns = async || {
        let columns = db.schema().columns("topics").await.unwrap();
        columns.into_iter().map(|c| c.name).collect::<Vec<_>>()
    };
    // The fixture schema holds Rails' own table of this name; the migrator makes its own.
    loco_orm::raw::execute("DROP TABLE IF EXISTS schema_migrations")
        .run()
        .on(db)
        .await
        .unwrap();
    let steps = |n: usize| {
        let mut all = Migrations::new();
        all = all.add(1, "add_stuff", AddStuff(false));
        if n > 1 {
            all = all.add(2, "remove_stuff", RemoveStuff);
        }
        if n > 2 {
            all = all.add(3, "add_stuff", AddStuff(true));
        }
        Migrator::new(db, all)
    };
    steps(1).up().await.unwrap();
    check("L1335/0:assert_operator", &columns().await);
    steps(2).up().await.unwrap();
    check("L1335/3:refute_operator", &columns().await);
    // SQLite supports DDL transactions: the column is added inside a block.
    let added = steps(3).up().await;
    // `assert_nothing_raised` records the block's value, `[]`: an empty list when it did not raise.
    check("L1346", &added.map(|_| Vec::<String>::new()));
}

#[tokio::test]
async fn transactions__test_sqlite_default_transaction_mode_is_immediate() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let seen = record_statements(cx.db());
    cx.db()
        .transaction::<_, _, Error>(async |tx| tx.materialize().await)
        .await
        .unwrap();
    check("L1365", &matched(&seen, &["BEGIN IMMEDIATE"]));
}

/// The Rails class is keyless and declares an empty `after_commit { }` "to trigger the
/// `has_transactional_callbacks` branch"; a Loco model with callbacks needs a key (`Keyed`), so the
/// class cannot be written as Rails has it (D404), and the row is a gap: the body
/// only shows that a keyless row created in a block that rolls back is not kept.
#[tokio::test]
async fn transactions__test_transaction_rollback_with_primarykeyless_tables() {
    use loco_orm_conformance::ar::be::BeKeyless;
    // The model has no `after_commit` here, as Rails' has: it cannot be written without a key. The
    // rollback below passes, so add the callback when the gap is built.
    if known_gap(
        loco_orm_conformance::oracle::Dialect::Sqlite,
        "keyless-callbacks",
    ) || known_gap(
        loco_orm_conformance::oracle::Dialect::Postgres,
        "keyless-callbacks",
    ) {
        return;
    }
    let cx = Cx::new(FIXTURES).await;
    let db = cx.db();
    loco_orm::raw::execute("DROP TABLE IF EXISTS transaction_without_primary_keys")
        .run()
        .on(db)
        .await
        .unwrap();
    loco_orm::raw::execute("CREATE TABLE transaction_without_primary_keys (thing_id integer)")
        .run()
        .on(db)
        .await
        .unwrap();
    let before = BeKeyless::query().count().on(db).await.unwrap();
    db.transaction::<_, _, loco_orm::Error>(async |tx| {
        BeKeyless::new().create().on(tx).await?;
        tx.set_rollback_only();
        Ok(())
    })
    .await
    .unwrap();
    let after = BeKeyless::query().count().on(db).await.unwrap();
    loco_orm::raw::execute("DROP TABLE IF EXISTS transaction_without_primary_keys")
        .run()
        .on(db)
        .await
        .unwrap();
    check("L1437", &(after - before));
}

#[tokio::test]
async fn transactions__test_unprepared_statement_materializes_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let seen = record_statements(cx.db());
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            // `Topic.where("1=1").first`
            Topic::filter(loco_orm::raw::condition("1=1"))
                .first()
                .on(tx)
                .await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L1454", &matched(&seen, &["BEGIN", "COMMIT"]));
}

#[tokio::test]
async fn transactions__test_prepared_statement_materializes_transaction() {
    let cx = Cx::new(FIXTURES).await;
    // `Topic.first` once before, so the second is a prepared statement.
    Topic::query()
        .order(Topic::id)
        .first()
        .on(cx.db())
        .await
        .unwrap();
    let seen = record_statements(cx.db());
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            Topic::query().order(Topic::id).first().on(tx).await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L1534", &matched(&seen, &["BEGIN", "COMMIT"]));
}

#[tokio::test]
async fn transactions__test_automatic_savepoint_in_outer_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = Topic::find(Id::new(topics::FIRST)).on(&tx).await.unwrap();
    // `Topic.transaction { @first.approved = true; @first.save!; raise }`.
    let block: Result<(), Raised> = tx
        .transaction(async |sp| {
            first
                .change()
                .set(Topic::approved, true)
                .update()
                .on(sp)
                .await?;
            Err(Raised::Bad)
        })
        .await;
    match block {
        Err(Raised::Bad) => {}
        other => panic!("the block's `raise` is its error: {other:?}"),
    }
    check("L1620", &approved(&tx, topics::FIRST).await.map(|a| !a));
}

#[tokio::test]
async fn transactions__test_transaction_isolation_read_committed() {
    if rails_skipped() {
        return;
    }
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let salary = async |db: &Db| Developer::find(Id::new(1)).on(db).await.map(|d| d.salary);
    let original = salary(db).await.unwrap();
    let temporary = 200_000;
    let mut workers = Vec::new();
    for _ in 0..3 {
        let db = db.clone();
        workers.push(tokio::spawn(async move {
            db.transaction::<_, _, Error>(async |tx| {
                let seen_first = Developer::find(Id::new(1)).on(tx).await?;
                Developer::find(Id::new(1))
                    .on(tx)
                    .await?
                    .change()
                    .set(Developer::salary, temporary)
                    .update()
                    .on(tx)
                    .await?;
                let seen_temporary = Developer::find(Id::new(1)).on(tx).await?.salary;
                Developer::find(Id::new(1))
                    .on(tx)
                    .await?
                    .change()
                    .set(Developer::salary, original.unwrap_or_default())
                    .update()
                    .on(tx)
                    .await?;
                let seen_back = Developer::find(Id::new(1)).on(tx).await?.salary;
                Ok((seen_first.salary, seen_temporary, seen_back))
            })
            .await
        }));
    }
    let observer = {
        let db = db.clone();
        tokio::spawn(async move {
            let mut seen = Vec::new();
            for _ in 0..10 {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                seen.push(
                    db.transaction::<_, _, Error>(async |tx| {
                        Ok(Developer::find(Id::new(1)).on(tx).await?.salary)
                    })
                    .await,
                );
            }
            seen
        })
    };
    let mut results = Vec::new();
    for worker in workers {
        results.push(worker.await.unwrap());
    }
    let watched = observer.await.unwrap();
    check_held(
        "L1698",
        &["assert_nothing_raised"],
        results.iter().all(Result::is_ok) && watched.iter().all(Result::is_ok),
    );
    for result in results {
        let (first, temporary, back) = result.unwrap();
        check("L1704", &first);
        check("L1711", &temporary);
        check("L1718", &back);
    }
    for seen in &watched {
        check("L1730", seen);
    }
    check("L1739", &salary(db).await);
}

// `add_cancelling_before_{destroy,validation,save}_with_db_side_effect_to_topic` defines a
// `before_*` callback that runs `Book.create` and then `throw :abort`: the extra `Book` is
// rolled back with the cancelled write (D395: the hook gets the write's executor).
async fn book_count(db: &impl Executor) -> i64 {
    Book::query().count().on(db).await.unwrap()
}

#[tokio::test]
async fn transactions__test_cancellation_from_before_destroy_rollbacks_in_destroy() {
    use loco_orm_conformance::ar::be::BeDestroyTopic;
    // `@first.destroy` outside any block: the transaction is the destroy's own.
    let cx = Cx::isolated(FIXTURES).await;
    let db = cx.db();
    let first = BeDestroyTopic::find(Id::new(topics::FIRST))
        .on(db)
        .await
        .unwrap();
    let before = book_count(db).await;
    let status = first.clone().destroy().on(db).await;
    check("L677", &!matches!(status, Err(Error::NotDestroyed { .. })));
    BeDestroyTopic::find(Id::new(topics::FIRST))
        .on(db)
        .await
        .unwrap();
    check_held("L679", &["assert_equal"], before == book_count(db).await);
}

#[tokio::test]
async fn transactions__test_cancellation_from_before_filters_rollbacks_in_filter() {
    use loco_orm_conformance::ar::be::BeSaveTopic;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = BeSaveTopic::find(Id::new(topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    let before = book_count(&tx).await;
    let status = first
        .change()
        .set(
            BeSaveTopic::author_name,
            Some("David_this_should_not_end_up_in_the_db".to_owned()),
        )
        .update()
        .on(&tx)
        .await;
    check("L689", &!matches!(status, Err(Error::Aborted { .. })));
    let reloaded = BeSaveTopic::find(Id::new(topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    check("L690", &reloaded.author_name);
    let made = book_count(&tx).await - before;
    let validation = cancelled_before_validation(&tx).await;
    check("L691", &validation.then_some(made));
}

/// The `validation` pass of the two tests that loop over `%w(validation save)`: a
/// `before_validation` that aborts fails the write and changes no row.
async fn cancelled_before_validation(tx: &impl Transact) -> bool {
    use loco_orm_conformance::ar::be::BeValidationTopic;
    let id = Id::new(topics::FIRST);
    let first = BeValidationTopic::find(id).on(tx).await.unwrap();
    let kept = first.author_name.clone();
    let status = first
        .change()
        .set(
            BeValidationTopic::author_name,
            Some("David_this_should_not_end_up_in_the_db".to_owned()),
        )
        .update()
        .on(tx)
        .await;
    let reloaded = BeValidationTopic::find(id).on(tx).await.unwrap();
    // `RecordInvalid`, with no error in it.
    let halted = matches!(status, Err(Error::Validation(ref errors)) if errors.is_empty());
    halted && reloaded.author_name == kept
}

#[tokio::test]
async fn transactions__test_cancellation_from_before_filters_rollbacks_in_filter_2() {
    use loco_orm_conformance::ar::be::BeSaveTopic;
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let first = BeSaveTopic::find(Id::new(topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    let before = book_count(&tx).await;
    // `save!` raises RecordNotSaved when a before callback aborts; the Rails test rescues it and
    // records no value for it, so the raise itself is the check.
    let raised = first
        .change()
        .set(
            BeSaveTopic::author_name,
            Some("David_this_should_not_end_up_in_the_db".to_owned()),
        )
        .update()
        .on(&tx)
        .await;
    let raised = matches!(raised, Err(Error::Aborted { .. }));
    let reloaded = BeSaveTopic::find(Id::new(topics::FIRST))
        .on(&tx)
        .await
        .unwrap();
    check("L705", &reloaded.author_name.filter(|_| raised));
    let made = book_count(&tx).await - before;
    let validation = cancelled_before_validation(&tx).await;
    check("L706", &validation.then_some(made));
}

// ---- unit TO (D216): lazy transactions, after_rollback, joinable blocks ------------------

use loco_orm::TxOptions;
use loco_orm_conformance::ar::to::{self as to_ar};

/// The statements a pool sent, by index, for `check_match`.
fn statement(seen: &to_ar::Statements, at: usize) -> String {
    seen.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(at)
        .cloned()
        .unwrap_or_default()
}

fn sent(seen: &to_ar::Statements) -> usize {
    seen.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .len()
}

#[tokio::test]
async fn transactions__test_transaction_after_rollback_callback() {
    use std::sync::{atomic::AtomicUsize, Arc};
    let cx = Cx::isolated(FIXTURES).await;
    let called = Arc::new(AtomicUsize::new(0));
    let reset = || called.store(0, std::sync::atomic::Ordering::SeqCst);
    // `Topic.current_transaction.after_rollback { .. }` with no transaction open: there is no
    // transaction to roll back, so it is never called (a `Db` has no `after_rollback`).
    check("L147", &seen(&called));

    reset();
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.after_rollback(called_by(&called));
            check("L152", &seen(&called));
            Ok(())
        })
        .await
        .unwrap();
    check("L154", &seen(&called));

    reset();
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.after_rollback(called_by(&called));
            check("L159", &seen(&called));
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap();
    check("L162", &seen(&called));

    // A savepoint that rolls back does not run the callback of the transaction around it.
    reset();
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.after_rollback(called_by(&called));
            tx.transaction::<_, _, Error>(async |sp| {
                sp.set_rollback_only();
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
    check("L171", &seen(&called));

    // A callback registered in the savepoint runs when the savepoint rolls back.
    reset();
    let (mut value, mut after_block) = (Some(0i64), 0);
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            value = tx
                .transaction::<_, _, Error>(async |sp| {
                    sp.after_rollback(called_by(&called));
                    sp.set_rollback_only();
                    Ok(None::<i64>)
                })
                .await?;
            after_block = seen(&called);
            Ok(())
        })
        .await
        .unwrap();
    check("L175", &value);
    check("L181", &after_block);
    check("L183", &seen(&called));
    unchecked(
        "L189",
        &["assert_raises"],
        "commit consumes the transaction: no callback can be registered on a finished one",
    );
}

#[tokio::test]
async fn transactions__test_empty_transaction_is_not_materialized() {
    let cx = Cx::isolated(FIXTURES).await;
    let seen = to_ar::record(cx.db());
    let mut ran = false;
    cx.db()
        .transaction::<_, _, Error>(async |_| {
            ran = true;
            Ok(())
        })
        .await
        .unwrap();
    check("L1448/0:assert", &ran);
    check("L1448/1:assert_equal", &sent(&seen));
}

#[tokio::test]
async fn transactions__test_nested_transactions_skip_excess_savepoints() {
    let cx = Cx::isolated(FIXTURES).await;
    let seen = to_ar::record(cx.db());
    // RealTransaction (begin..commit); the blocks that open in a transaction that has
    // written nothing restart it instead of taking a savepoint of their own.
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.transaction::<_, _, Error>(async |a| {
                Topic::query().all_rows().delete_all().on(a).await?;
                a.transaction::<_, _, Error>(async |b| {
                    b.transaction::<_, _, Error>(async |c| {
                        Topic::query().all_rows().delete_all().on(c).await?;
                        Ok(())
                    })
                    .await
                })
                .await
            })
            .await?;
            Topic::query().all_rows().delete_all().on(tx).await?;
            Ok(())
        })
        .await
        .unwrap();
    check("L1488", &sent(&seen));
    let expected = [
        "(?i)BEGIN",
        "(?i)DELETE",
        "(?i)^SAVEPOINT",
        "(?i)DELETE",
        "(?i)^RELEASE",
        "(?i)DELETE",
        "(?i)COMMIT",
    ];
    for (at, pattern) in expected.iter().enumerate() {
        let key = if at == 0 {
            "L1490".to_owned()
        } else {
            format!("L1490#{at}")
        };
        check_match(&key, &statement(&seen, at), pattern);
    }
}

#[tokio::test]
async fn transactions__test_nested_transactions_after_disable_lazy_transactions() {
    let cx = Cx::isolated(FIXTURES).await;
    let seen = to_ar::record(cx.db());
    // `disable_lazy_transactions!`: the `BEGIN` goes out at once, and a block that is not a
    // restart of its parent sends its `SAVEPOINT` even with nothing inside.
    cx.db()
        .transaction_with(TxOptions::new().eager(), async |tx| {
            tx.transaction::<_, _, Error>(async |a| {
                Topic::query().all_rows().delete_all().on(a).await?;
                a.transaction::<_, _, Error>(async |b| {
                    b.transaction::<_, _, Error>(async |_| Ok(())).await
                })
                .await
            })
            .await?;
            Topic::query().all_rows().delete_all().on(tx).await?;
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
    check("L1524", &sent(&seen));
    let expected = [
        "(?i)BEGIN",
        "(?i)DELETE",
        "(?i)^SAVEPOINT",
        "(?i)^RELEASE",
        "(?i)DELETE",
        "(?i)COMMIT",
    ];
    for (at, pattern) in expected.iter().enumerate() {
        let key = if at == 0 {
            "L1526".to_owned()
        } else {
            format!("L1526#{at}")
        };
        check_match(&key, &statement(&seen, at), pattern);
    }
}

#[tokio::test]
async fn transactions__test_savepoint_does_not_materialize_transaction() {
    let cx = Cx::isolated(FIXTURES).await;
    let seen = to_ar::record(cx.db());
    let mut ran = false;
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.transaction::<_, _, Error>(async |_| {
                ran = true;
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
    check("L1541/0:assert", &ran);
    check("L1541/1:assert_equal", &sent(&seen));
}

#[tokio::test]
async fn transactions__test_raising_does_not_materialize_transaction() {
    let cx = Cx::isolated(FIXTURES).await;
    let seen = to_ar::record(cx.db());
    let mut ran = false;
    let block: std::result::Result<(), Raised> = cx
        .db()
        .transaction(async |_| {
            ran = true;
            Err(Raised::Bad)
        })
        .await;
    check("L1549/0:assert", &matches!(block, Err(Raised::Bad)));
    check("L1549/1:assert", &ran);
    check("L1549/2:assert_equal", &sent(&seen));
}

#[tokio::test]
async fn transactions__test_transactions_can_be_manually_materialized() {
    let cx = Cx::isolated(FIXTURES).await;
    let seen = record_statements(cx.db());
    let mut ran = false;
    cx.db()
        .transaction::<_, _, Error>(async |tx| {
            tx.materialize().await?;
            ran = true;
            Ok(())
        })
        .await
        .unwrap();
    check("L1581", &matched(&seen, &["begin", "commit"]));
    check("L1581/0:assert", &ran);
    // `matched_queries.size`: the statements that match `/BEGIN|COMMIT/i`.
    let matching = seen
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .filter(|sql| sql.to_lowercase().contains("begin") || sql.to_lowercase().contains("commit"))
        .count();
    check("L1581/1:assert_operator", &matching);
}

#[tokio::test]
#[allow(
    clippy::match_same_arms,
    reason = "the arms stay apart to mirror the Rails case table; test code"
)]
async fn transactions__test_no_automatic_savepoint_for_inner_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `Topic.transaction { .. }` is a savepoint of the test's transaction (the fixtures
    // transaction is not joinable); the inner `Topic.transaction` joins it, so it is the same
    // handle: its `raise` is rescued and the write it made first stays (no savepoint of its
    // own; `loco-orm/tests/to_features.rs` counts the statements).
    tx.transaction::<_, _, Error>(async |sp| {
        let first = Topic::find(Id::new(topics::FIRST)).on(sp).await?;
        let first = first
            .change()
            .set(Topic::approved, true)
            .update()
            .on(sp)
            .await?;
        let inner = async {
            first
                .change()
                .set(Topic::approved, false)
                .update()
                .on(sp)
                .await?;
            Err::<(), Raised>(Raised::Bad)
        }
        .await;
        match inner {
            Err(Raised::Bad) => Ok(()),
            Err(Raised::Orm(e)) => Err(e),
            Ok(()) => Ok(()),
        }
    })
    .await
    .unwrap();
    check("L1641", &approved(&tx, topics::FIRST).await.map(|a| !a));
}

/// `ActiveRecord.after_all_transactions_commit` waits for every open transaction, on every
/// connection (`ARUnit2Model.transaction { Topic.transaction { .. } }`). With no ambient
/// connection to ask, the blocks are named: `after_all_commit(&[outer, inner], f)`; the outer
/// block belongs to a second database, as `ARUnit2Model` does.
#[tokio::test]
async fn transactions__test_after_current_transaction_commit_multidb_nested_transactions() {
    use std::sync::{atomic::AtomicUsize, Arc};
    let cx = Cx::isolated(FIXTURES).await;
    let called = Arc::new(AtomicUsize::new(0));
    let other = Db::connect("sqlite::memory:").await.unwrap();
    let (mut inside, mut after_inner) = (0, 0);
    other
        .transaction::<_, _, loco_orm::Error>(async |outer| {
            cx.db()
                .transaction::<_, _, loco_orm::Error>(async |inner| {
                    loco_orm::after_all_commit(&[outer, inner], called_by(&called));
                    inside = seen(&called);
                    Ok(())
                })
                .await?;
            after_inner = seen(&called);
            Ok(())
        })
        .await
        .unwrap();
    check("L85", &inside);
    check("L87", &after_inner);
    check("L89", &seen(&called));
}

// `break` and `return` out of a transaction block (Rails 7.1+) commit the work done so
// far. A block's value is its `Result`: leaving early is returning `Ok` before the dead
// code, and the block commits (D575, was R09).
#[tokio::test]
async fn transactions__test_break_from_transaction_commits() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _block: Result<()> = tx
        .transaction(async |sp| {
            check("L501", &approved(sp, topics::FIRST).await.map(|a| !a));
            set_approved(sp, topics::FIRST, true).await?;
            // `break if true`: nothing after this runs.
            Ok(())
        })
        .await;
    check("L511", &approved(&tx, topics::FIRST).await);
    check("L512", &approved(&tx, topics::SECOND).await);
}

#[tokio::test]
async fn transactions__test_return_from_transaction_commits() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    let _block: Result<()> = tx
        .transaction(async |sp| {
            check("L534", &approved(sp, topics::FIRST).await.map(|a| !a));
            set_approved(sp, topics::FIRST, true).await?;
            // `return if true`.
            Ok(())
        })
        .await;
    check("L547", &approved(&tx, topics::FIRST).await);
    check("L548", &approved(&tx, topics::SECOND).await);
}

#[tokio::test]
async fn transactions__test_deprecation_on_ruby_timeout_outside_inner_transaction() {
    let cx = Cx::new(FIXTURES).await;
    let tx = cx.tx().await;
    // `catch { Topic.transaction { Topic.transaction(requires_new: true) { first.approved = true;
    // first.save! }; throw timeout } }`: the throw leaves the outer block, which commits what the
    // inner savepoint wrote. Rust has no `throw`, so the early `Ok` is it; the deprecation Rails
    // asserts away (`assert_not_deprecated`) has no counterpart here: nothing warns.
    let block: Result<()> = tx
        .transaction(async |outer| {
            outer
                .transaction::<_, _, Error>(async |inner| {
                    set_approved(inner, topics::FIRST, true).await
                })
                .await?;
            Ok(())
        })
        .await;
    block.unwrap();
    unchecked(
        "L483",
        &["assert"],
        "assert_not_deprecated: leaving a block early has no deprecated form here",
    );
    check("L496", &approved(&tx, topics::FIRST).await);
}
