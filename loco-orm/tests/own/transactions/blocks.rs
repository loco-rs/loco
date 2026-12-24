//! Nested blocks: when a job queued in one is sent, what an empty one sends, what a dropped one leaves.
use std::future::IntoFuture;
use std::time::Duration;

use loco_orm::exec::{Current, Deferred, Executor};
use loco_orm::prelude::*;
use loco_orm::{
    raw, ConnectOptions, Db, DeprecatedAssociations, DeprecationMode, Dialect, Error, Isolation,
    Op, Transaction, TxOptions,
};

use super::connections::Line;
use super::{count, dbs, run, statements, targets, File, Log};

/// Queue a job the way a job queue does inside a transaction: sent once the work around it is kept.
fn enqueue(on: &impl Executor, log: &Log, job: &str) {
    let (log, job) = (log.clone(), job.to_owned());
    on.__defer(Deferred::enqueue(move |_op, _db| {
        Box::pin(async move {
            log.push(job);
            Ok(())
        })
    }))
    .unwrap();
}

/// The two kinds of transaction whose own commit nobody waits for.
async fn unwaited(db: &Db, fixture: bool) -> Transaction<'_> {
    if fixture {
        let tx = db.begin().await.unwrap();
        tx.__fixture();
        tx
    } else {
        let options = TxOptions::new().joinable(false);
        db.begin_with(options).await.unwrap()
    }
}

/// Under a test's fixture transaction, or one opened with `joinable(false)`, the outermost block is
/// what the application sees as its transaction: its jobs go out when that block ends, not when a
/// block inside it does, and not when it rolls back.
#[tokio::test]
async fn a_job_is_sent_when_the_outermost_block_ends() {
    for db in dbs("own_tx_jobs").await {
        for fixture in [true, false] {
            let log = Log::default();
            let tx = unwaited(&db, fixture).await;

            let outer = tx.begin_savepoint().await.unwrap();
            enqueue(&outer, &log, "outer");
            let inner = outer.begin_savepoint().await.unwrap();
            enqueue(&inner, &log, "inner");
            inner.commit().await.unwrap();
            assert_eq!(log.all(), [""; 0], "sent while the outer block is open");
            outer.commit().await.unwrap();
            assert_eq!(log.all(), ["outer", "inner"], "fixture: {fixture}");

            let undone = tx.begin_savepoint().await.unwrap();
            enqueue(&undone, &log, "undone");
            undone.rollback().await.unwrap();
            let kept = tx.begin_savepoint().await.unwrap();
            let lost = kept.begin_savepoint().await.unwrap();
            enqueue(&lost, &log, "lost");
            lost.rollback().await.unwrap();
            enqueue(&kept, &log, "kept");
            kept.commit().await.unwrap();
            tx.commit().await.unwrap();
            assert_eq!(log.all(), ["outer", "inner", "kept"], "fixture: {fixture}");
        }
        db.close().await;
    }
}

/// In an ordinary transaction every job waits for the `COMMIT`.
#[tokio::test]
async fn a_job_of_a_nested_block_waits_for_the_commit() {
    for db in dbs("own_tx_jobs_wait").await {
        let log = Log::default();
        let tx = db.begin().await.unwrap();
        let block = tx.begin_savepoint().await.unwrap();
        enqueue(&block, &log, "job");
        block.commit().await.unwrap();
        assert_eq!(log.all(), [""; 0]);
        tx.commit().await.unwrap();
        assert_eq!(log.all(), ["job"]);
        db.close().await;
    }
}

/// What a job queue asks before it holds a job back.
#[tokio::test]
async fn a_job_waits_only_for_a_commit_that_matters() {
    fn waits() -> bool {
        Current::__peek().is_some_and(|current| current.__defers_enqueues())
    }
    for db in dbs("own_tx_jobs_ask").await {
        assert!(!db.scope(async { waits() }).await, "no transaction");
        let tx = db.begin().await.unwrap();
        assert!(tx.scope(async { waits() }).await, "a transaction");
        tx.rollback().await.unwrap();
        for fixture in [true, false] {
            let tx = unwaited(&db, fixture).await;
            assert!(!tx.scope(async { waits() }).await, "fixture: {fixture}");
            let block = tx.begin_savepoint().await.unwrap();
            assert!(block.scope(async { waits() }).await, "fixture: {fixture}");
            block.commit().await.unwrap();
            tx.rollback().await.unwrap();
        }
        db.close().await;
    }
}

/// A nested block that does nothing sends nothing, in a lazy transaction and under a fixture
/// transaction, which is itself eager (Rails `begin_transaction(_lazy: false)`).
#[tokio::test]
async fn an_empty_nested_block_sends_no_savepoint() {
    for db in dbs("own_tx_empty").await {
        for fixture in [false, true] {
            let options = if fixture {
                TxOptions::new().eager()
            } else {
                TxOptions::new().lazy()
            };
            let tx = db.begin_with(options).await.unwrap();
            if fixture {
                tx.__fixture();
            }
            let insert = "INSERT INTO rows_of (title) VALUES ('x')";
            raw::execute(insert).run().on(&tx).await.unwrap();
            let sent = statements(&db);
            tx.transaction::<_, _, Error>(async |_| Ok(()))
                .await
                .unwrap();
            assert_eq!(sent.all(), [""; 0], "fixture: {fixture}");
            tx.transaction::<_, _, Error>(async |block| {
                raw::execute(insert).run().on(block).await?;
                Ok(())
            })
            .await
            .unwrap();
            assert_eq!(sent.count("SAVEPOINT"), 1, "fixture: {fixture}");
            tx.rollback().await.unwrap();
        }
        db.close().await;
    }
}

/// A nested block dropped half way is undone by the next statement, once. The work runs on a thread
/// of its own, so one that never ends fails the test instead of hanging it.
#[test]
fn a_dropped_nested_block_is_undone_once() {
    let (done, wait) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                for db in dbs("own_tx_dropped").await {
                    let sent = statements(&db);
                    let insert = "INSERT INTO rows_of (title) VALUES ('x')";
                    let tx = db.begin().await.unwrap();
                    for _ in 0..2 {
                        raw::execute(insert).run().on(&tx).await.unwrap();
                        let block = tx.begin_savepoint().await.unwrap();
                        raw::execute(insert).run().on(&block).await.unwrap();
                        drop(block);
                    }
                    raw::execute(insert).run().on(&tx).await.unwrap();
                    tx.commit().await.unwrap();
                    assert_eq!(sent.count("ROLLBACK TO SAVEPOINT"), 2);
                    assert_eq!(count(&db, "rows_of").await, 3);
                    db.close().await;
                }
            });
        done.send(()).unwrap();
    });
    wait.recv_timeout(Duration::from_secs(30))
        .expect("the statement after a dropped block ends, with the block undone");
}

#[model(table_name = "rows_of", callbacks)]
pub struct Saved {
    pub id: Id<Saved>,
    pub title: String,
}

static COMMITTED: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

impl Callbacks for Saved {
    fn after_commit(&self, _op: Op) {
        COMMITTED.lock().unwrap().push(self.title.clone());
    }
}

/// A save outside a transaction is one statement that commits by itself. A caller that goes away
/// once it was sent (a client that hung up) does not lose the row's `after_commit`.
#[tokio::test]
async fn a_save_dropped_after_it_was_sent_still_runs_after_commit() {
    let file = File::new("carried");
    let options = targets("own_tx_carried").await.into_iter().skip(1);
    // With `synchronous` at its default a SQLite save runs on the calling thread, within one poll:
    // it cannot be dropped half way. With FULL a worker thread runs it.
    let sqlite = ConnectOptions::new(file.url()).synchronous(loco_orm::Synchronous::Full);
    for options in std::iter::once(sqlite).chain(options) {
        let db = Db::connect_with(options.clone()).await.unwrap();
        let other = Db::connect_with(options).await.unwrap();
        let id = match db.dialect() {
            Dialect::Postgres => "BIGSERIAL",
            _ => "INTEGER",
        };
        let table = format!("CREATE TABLE rows_of (id {id} PRIMARY KEY, title TEXT)");
        run(&db, &table).await;
        let title = format!("{:?}", db.dialect());
        // The first save of a model runs in a transaction, which shows what its callbacks need.
        Saved::new()
            .set(Saved::title, "first")
            .create()
            .on(&db)
            .await
            .unwrap();
        // The save is sent and not answered for a while. On PostgreSQL it waits for a lock. On SQLite a save that
        // waits for another writer of this process is not sent yet, so a trigger keeps this one busy.
        let mut lock = None;
        if db.dialect() == Dialect::Postgres {
            let held = other.begin().await.unwrap();
            raw::execute("LOCK TABLE rows_of")
                .run()
                .on(&held)
                .await
                .unwrap();
            lock = Some(held);
        } else {
            run(
                &db,
                "CREATE VIEW slow AS WITH RECURSIVE n(i) AS \
                 (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 10000000) SELECT max(i) AS i FROM n",
            )
            .await;
            run(
                &db,
                "CREATE TRIGGER slow_save AFTER INSERT ON rows_of BEGIN SELECT i FROM slow; END",
            )
            .await;
        }
        let save = Saved::new()
            .set(Saved::title, title.as_str())
            .create()
            .on(&db)
            .into_future();
        let dropped = tokio::time::timeout(Duration::from_millis(500), save).await;
        assert!(dropped.is_err(), "{title}: {dropped:?}");
        if let Some(held) = lock {
            held.rollback().await.unwrap();
        }
        db.finish_callbacks().await;
        assert_eq!(count(&db, "rows_of").await, 2);
        let committed = COMMITTED.lock().unwrap().clone();
        assert_eq!(committed.iter().filter(|t| **t == title).count(), 1);
        db.close().await;
        other.close().await;
    }
}

/// An open guard holds back the statements of its own database only.
#[tokio::test]
async fn a_guard_on_another_database_is_no_concern() {
    let all = dbs("own_tx_other").await;
    let other = dbs("own_tx_other_too").await.swap_remove(0);
    for db in all {
        db.scope(async {
            let tx = other.begin().await.unwrap();
            assert_eq!(Line::query().count().await.unwrap(), 0);
            tx.rollback().await.unwrap();
        })
        .await;
        db.close().await;
    }
}

#[model(table_name = "own_posts")]
#[has_many(notes: Note, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub updated_at: Timestamp,
}

#[model(table_name = "own_notes")]
#[belongs_to(post: Post, touch)]
pub struct Note {
    pub id: Id<Note>,
    pub post_id: Id<Post>,
}

/// `no_touching` holds inside the transaction a save opens for itself.
#[tokio::test]
async fn a_save_under_no_touching_leaves_its_parent() {
    const THEN: &str = "2001-02-03T04:05:06Z";
    for db in dbs("own_tx_untouched").await {
        let (id, time) = match db.dialect() {
            Dialect::Postgres => ("BIGSERIAL PRIMARY KEY", "TIMESTAMPTZ"),
            _ => ("INTEGER PRIMARY KEY", "TEXT"),
        };
        run(
            &db,
            &format!("CREATE TABLE own_posts (id {id}, updated_at {time} NOT NULL)"),
        )
        .await;
        run(
            &db,
            &format!("CREATE TABLE own_notes (id {id}, post_id BIGINT NOT NULL)"),
        )
        .await;
        run(
            &db,
            &format!("INSERT INTO own_posts (updated_at) VALUES ('{THEN}')"),
        )
        .await;
        let post = async || Post::query().first().on(&db).await.unwrap().unwrap();
        let first = post().await;
        let quiet = db.no_touching::<Post>();
        let note = || Note::new().set(Note::post_id, first.id).create();
        note().on(&quiet).await.unwrap();
        assert_eq!(post().await.updated_at, first.updated_at);
        note().on(&db).await.unwrap();
        assert_ne!(post().await.updated_at, first.updated_at);
        db.close().await;
    }
}

#[tokio::test]
async fn a_transaction_has_the_isolation_asked_for() {
    let levels = [
        (Isolation::ReadUncommitted, "read uncommitted"),
        (Isolation::ReadCommitted, "read committed"),
        (Isolation::RepeatableRead, "repeatable read"),
        (Isolation::Serializable, "serializable"),
    ];
    for db in dbs("own_tx_level").await.into_iter().skip(1) {
        for (level, wanted) in levels {
            assert_eq!(level.sql().to_lowercase(), wanted);
            let options = TxOptions::new().isolation(level);
            let tx = db.begin_with(options).await.unwrap();
            let sql = "SELECT current_setting('transaction_isolation')";
            let (now,) = raw::query::<(String,)>(sql).one().on(&tx).await.unwrap();
            assert_eq!(now, wanted);
            tx.rollback().await.unwrap();
        }
        db.close().await;
    }
}

/// A transaction dropped open undoes its work, says so, and gives its connection back.
#[tokio::test]
async fn a_dropped_transaction_runs_what_waited_for_a_rollback() {
    for db in dbs("own_tx_abandoned").await {
        let log = Log::default();
        let tx = db.begin().await.unwrap();
        Line::new().create().on(&tx).await.unwrap();
        let to = log.clone();
        tx.after_rollback(move || to.push("undone"));
        drop(tx);
        assert!(log.all().is_empty(), "the rollback has not run yet");
        assert_eq!(count(&db, "rows_of").await, 0);
        for _ in 0..200 {
            if !log.all().is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(log.all(), ["undone"]);
        db.close().await;
    }
}

/// `set_rollback_only` through a [`Current`] undoes the block it stands for and keeps its value.
#[tokio::test]
async fn the_current_block_can_be_marked_for_rollback() {
    for db in dbs("own_tx_marked").await {
        let kept = db.transaction::<_, _, Error>(async |tx| {
            Line::new().create().on(tx).await?;
            Current::get()?.set_rollback_only();
            Ok(7)
        });
        assert_eq!(kept.await.unwrap(), 7);
        assert_eq!(count(&db, "rows_of").await, 0);
        db.close().await;
    }
}

/// `SQLite` takes the write lock at `BEGIN` unless told to wait for the first write.
#[tokio::test]
async fn a_deferred_transaction_begins_without_the_write_lock() {
    let db = dbs("own_tx_deferred").await.swap_remove(0);
    for (options, begin) in [
        (TxOptions::new(), "BEGIN IMMEDIATE"),
        (TxOptions::new().deferred(), "BEGIN"),
    ] {
        let sent = statements(&db);
        let tx = db.begin_with(options).await.unwrap();
        Line::new().create().on(&tx).await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(sent.all()[0], begin);
    }
}

#[model(table_name = "own_carts")]
#[has_many(lines: CartLine, foreign_key = cart_id)]
#[has_many(old_lines: CartLine, foreign_key = cart_id, deprecated)]
pub struct Cart {
    pub id: Id<Cart>,
    pub updated_at: Timestamp,
}

#[model(table_name = "own_cart_lines")]
#[belongs_to(cart: Cart, touch)]
pub struct CartLine {
    pub id: Id<CartLine>,
    pub cart_id: Id<Cart>,
}

async fn carts(db: &Db) {
    let (id, time) = match db.dialect() {
        Dialect::Postgres => ("BIGSERIAL PRIMARY KEY", "TIMESTAMPTZ"),
        _ => ("INTEGER PRIMARY KEY", "TEXT"),
    };
    for sql in [
        format!("CREATE TABLE own_carts (id {id}, updated_at {time} NOT NULL)"),
        format!("CREATE TABLE own_cart_lines (id {id}, cart_id BIGINT NOT NULL)"),
    ] {
        run(db, &sql).await;
    }
}

/// Rails `touch_later`: a transaction that saves many children touches their parent once.
#[tokio::test]
async fn a_parent_is_touched_once_per_transaction() {
    for db in dbs("own_tx_touch_once").await {
        carts(&db).await;
        let cart = Cart::new().create().on(&db).await.unwrap();
        let sent = statements(&db);
        db.transaction::<_, _, Error>(async |tx| {
            for _ in 0..3 {
                let line = CartLine::new().set(CartLine::cart_id, cart.id);
                line.create().on(tx).await?;
            }
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(sent.count("UPDATE"), 1, "{:?}", sent.all());
        db.close().await;
    }
}

/// The transaction a test runs in never commits, so what it saves outside a block touches its parent
/// at once.
#[tokio::test]
async fn a_parent_is_touched_at_once_in_the_transaction_of_a_test() {
    for db in dbs("own_tx_touch_fixture").await {
        carts(&db).await;
        let old = Timestamp::from_timestamp(1, 0).unwrap();
        let cart = Cart::new().set(Cart::updated_at, old).create();
        let cart = cart.on(&db).await.unwrap();
        let tx = db.begin().await.unwrap();
        tx.__fixture();
        let line = CartLine::new().set(CartLine::cart_id, cart.id).create();
        line.on(&tx).await.unwrap();
        assert!(cart.reload().on(&tx).await.unwrap().updated_at > old);
        tx.rollback().await.unwrap();
        db.close().await;
    }
}

/// `ActiveRecord.deprecated_associations_options = { mode: :raise }`.
#[tokio::test]
async fn a_deprecated_association_can_be_refused() {
    for db in dbs("own_tx_deprecated").await {
        carts(&db).await;
        let cart = Cart::new().create().on(&db).await.unwrap();
        db.set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Raise));
        let refused = cart.related(Cart::old_lines).all().on(&db).await;
        assert!(matches!(refused, Err(Error::DeprecatedAssociation(_))));
        let refused = cart.related(Cart::old_lines).delete_all().on(&db).await;
        assert!(matches!(refused, Err(Error::DeprecatedAssociation(_))));
        assert!(cart
            .related(Cart::lines)
            .all()
            .on(&db)
            .await
            .unwrap()
            .is_empty());
        db.close().await;
    }
}
