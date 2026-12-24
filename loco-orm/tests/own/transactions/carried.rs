//! Transactions whose caller went away, and the errors that then have nobody to go to.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
use std::sync::{Arc, Mutex};
use std::task::Poll;
use std::time::Duration;

use loco_orm::exec::{Deferred, Executor};
use loco_orm::{raw, Db, Primary};

use super::{count, dbs, run, File, Log};

const ADD: &str = "INSERT INTO rows_of (title) VALUES ('x')";

async fn add(on: &impl Primary) {
    raw::execute(ADD).run().on(on).await.unwrap();
}

fn unseen(db: &Db) -> Log {
    let log = Log::default();
    let to = log.clone();
    db.on_callback_error(move |error| to.push(error.to_string()));
    log
}

/// Polls `future` once and drops it, as a request whose client hung up.
async fn hang_up<F: Future>(future: F) {
    let mut future = Box::pin(future);
    std::future::poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx).is_ready())).await;
}

/// A commit whose caller hung up is finished, its callbacks run, and `finish_callbacks` waits for them.
#[tokio::test]
async fn a_commit_nobody_waits_for_is_finished() {
    for db in dbs("own_tx_carry_commit").await {
        let log = Log::default();
        let tx = db.begin().await.unwrap();
        add(&tx).await;
        let to = log.clone();
        tx.after_commit(move || to.push("committed"));
        hang_up(tx.commit()).await;
        db.finish_callbacks().await;
        assert_eq!(log.all(), ["committed"]);
        assert_eq!(count(&db, "rows_of").await, 1);
        db.close().await;
    }
}

/// A callback that panics after its caller hung up is reported; the task it ran on lives on.
#[tokio::test]
async fn a_panic_nobody_waits_for_is_reported() {
    for db in dbs("own_tx_carry_panic").await {
        let errors = unseen(&db);
        for how in ["commit", "drop"] {
            let tx = db.begin().await.unwrap();
            add(&tx).await;
            if how == "commit" {
                tx.__defer(Deferred::enqueue(|_op, _db| {
                    Box::pin(async {
                        // The caller hangs up here.
                        tokio::task::yield_now().await;
                        panic!("no stock")
                    })
                }))
                .unwrap();
                hang_up(tx.commit()).await;
            } else {
                tx.after_rollback(|| panic!("{}", "no stock".to_owned()));
                drop(tx);
            }
            db.finish_callbacks().await;
            let heard = errors.all();
            assert!(
                heard.last().is_some_and(|e| e.contains("no stock")),
                "{how}: {heard:?}"
            );
        }
        assert_eq!(errors.all().len(), 2);
        assert_eq!(count(&db, "rows_of").await, 1, "the commit stands");
        db.close().await;
    }
}

/// Waiting from inside such a callback returns at once: it would wait for itself.
#[tokio::test]
async fn a_carried_callback_can_ask_to_finish_callbacks() {
    for db in dbs("own_tx_carry_self").await {
        let log = Log::default();
        let tx = db.begin().await.unwrap();
        add(&tx).await;
        let to = log.clone();
        tx.__defer(Deferred::enqueue(move |_op, db| {
            Box::pin(async move {
                db.finish_callbacks().await;
                to.push("done");
                Ok(())
            })
        }))
        .unwrap();
        hang_up(tx.commit()).await;
        tokio::time::timeout(Duration::from_secs(20), db.finish_callbacks())
            .await
            .unwrap();
        assert_eq!(log.all(), ["done"]);
        db.close().await;
    }
}

/// The context captured where a transaction is dropped is around its callbacks.
#[tokio::test]
async fn callbacks_run_in_the_context_of_the_caller() {
    tokio::task_local! { static REQUEST: u32; }
    for db in dbs("own_tx_carry_context").await {
        let log = Log::default();
        db.__carry_context(|| {
            let request = REQUEST.get();
            Box::new(move |work| Box::pin(REQUEST.scope(request, work)))
        });
        REQUEST
            .scope(7, async {
                let tx = db.begin().await.unwrap();
                add(&tx).await;
                let to = log.clone();
                tx.after_rollback(move || to.push(format!("request {}", REQUEST.get())));
                drop(tx);
            })
            .await;
        db.finish_callbacks().await;
        assert_eq!(log.all(), ["request 7"]);
        db.close().await;
    }
}

/// A transaction dropped where no runtime is left still runs its rollback callbacks, and a panic of one stays
/// inside the drop.
#[test]
fn a_transaction_may_outlive_its_runtime() {
    let runtime = || tokio::runtime::Runtime::new().unwrap();
    let first = runtime();
    let file = File::new("carry-late");
    let on_file = first.block_on(async {
        let db = Db::connect(&file.url()).await.unwrap();
        run(
            &db,
            "CREATE TABLE rows_of (id INTEGER PRIMARY KEY, title TEXT)",
        )
        .await;
        db
    });
    // An in-memory database ends with its connection.
    let mut all = first.block_on(dbs("own_tx_carry_late"));
    all[0] = on_file;
    for db in all {
        let (log, errors) = (Log::default(), unseen(&db));
        for fails in [false, true] {
            let tx = first.block_on(async {
                let tx = db.begin().await.unwrap();
                add(&tx).await;
                tx
            });
            let to = log.clone();
            tx.after_rollback(move || {
                to.push("undone");
                assert!(!fails, "no stock");
            });
            drop(tx);
        }
        assert_eq!(log.all(), ["undone", "undone"]);
        assert_eq!(errors.all().len(), 1);
        assert!(errors.all()[0].contains("no stock"), "{:?}", errors.all());
        assert_eq!(first.block_on(count(&db, "rows_of")), 0);
    }
}

/// The messages logged at `error` on this thread.
#[derive(Clone, Default)]
struct Logged(Arc<Mutex<usize>>);

impl tracing::Subscriber for Logged {
    fn enabled(&self, of: &tracing::Metadata<'_>) -> bool {
        *of.level() == tracing::Level::ERROR
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, _: &tracing::Event<'_>) {
        *self.0.lock().unwrap() += 1;
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// Without an observer such an error is logged; with one it is the observer's to tell.
#[tokio::test]
async fn an_error_nobody_observes_is_logged() {
    let logged = Logged::default();
    let _guard = tracing::subscriber::set_default(logged.clone());
    for db in dbs("own_tx_carry_log").await {
        *logged.0.lock().unwrap() = 0;
        for observed in [false, true] {
            if observed {
                unseen(&db);
            }
            let tx = db.begin().await.unwrap();
            add(&tx).await;
            tx.after_rollback(|| panic!("no stock"));
            drop(tx);
            db.finish_callbacks().await;
            assert_eq!(*logged.0.lock().unwrap(), 1, "observed: {observed}");
        }
        db.close().await;
    }
}
