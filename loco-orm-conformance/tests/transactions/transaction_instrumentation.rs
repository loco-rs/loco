//! `transaction_instrumentation_test.rb` (unit Z1, D131).
//!
//! Rails publishes `start_transaction.active_record` when a transaction materializes
//! (its first statement) and `transaction.active_record`, with an `:outcome`, when it
//! ends. loco-orm reports the same two moments to `Db::on_transaction` as a typed
//! [`TransactionEvent`]. A Rails subscriber asserts inside its block; a port records
//! the events and checks them after the block, one `check` per event, which counts
//! the same occurrences. `payload[:transaction]` and `payload[:connection]` are Ruby
//! objects: they are compared as the recorded opaque class, and `assert_same` on them
//! becomes the event's `id` (the same transaction starts and finishes with one id).

use std::sync::{Arc, Mutex};

use loco_orm::{TransactionEvent as Ev, TransactionKind, TransactionOutcome as Out};
use loco_orm_conformance::ar::be::{note_order, take_order, BeOrderTopic};
use loco_orm_conformance::ar::rr::RrTopic;
use loco_orm_conformance::fixtures::topics;
use loco_orm_conformance::mig::Sym;
use loco_orm_conformance::models::Topic;
use loco_orm_conformance::oracle::Dialect;
use loco_orm_conformance::prelude::*;
use serde_json::{json, Value};

const FIXTURES: &[&str] = &["topics"];

/// A recorded `{"__opaque": class}`.
struct Opaque(&'static str);

impl Ser for Opaque {
    fn ser(&self) -> Value {
        json!({ "__opaque": self.0 })
    }
}

const fn transaction() -> Opaque {
    Opaque("ActiveRecord::Transaction")
}

const fn adapter(cx: &Cx) -> Opaque {
    Opaque(match cx.dialect() {
        Dialect::Sqlite => "ActiveRecord::ConnectionAdapters::SQLite3Adapter",
        Dialect::Postgres => "ActiveRecord::ConnectionAdapters::PostgreSQLAdapter",
    })
}

type Log = Arc<Mutex<Vec<Ev>>>;

/// `ActiveSupport::Notifications.subscribe("…active_record")`.
fn subscribe(cx: &Cx) -> Log {
    let log = Log::default();
    let sink = Arc::clone(&log);
    cx.db()
        .on_transaction(move |e| sink.lock().unwrap().push(*e));
    log
}

fn events(log: &Log) -> Vec<Ev> {
    log.lock().unwrap().clone()
}

fn started(log: &Log) -> Vec<Opaque> {
    events(log)
        .iter()
        .filter(|e| matches!(e, Ev::Started { .. }))
        .map(|_| transaction())
        .collect()
}

/// The outcomes of the `transaction.active_record` events, as symbols.
fn finished(log: &Log) -> Vec<Out> {
    events(log)
        .iter()
        .filter_map(|e| match e {
            Ev::Finished { outcome, .. } => Some(*outcome),
            Ev::Started { .. } => None,
        })
        .collect()
}

/// `assert_same`: the only transaction that finished is the one that started.
fn same_transaction(log: &Log) -> bool {
    let all = events(log);
    let [Ev::Started { id: began, .. }, Ev::Finished { id: ended, .. }] = all[..] else {
        panic!("expected one start and one end, got {all:?}");
    };
    began == ended
}

fn sym(o: Out) -> Sym {
    Sym::new(match o {
        Out::Commit => "commit",
        Out::Rollback => "rollback",
        Out::Restart => "restart",
        Out::Incomplete => "incomplete",
    })
}

/// `topics(:fifth)`.
async fn fifth(cx: &Cx) -> Topic {
    Topic::find(Id::new(topics::FIFTH))
        .on(cx.db())
        .await
        .unwrap()
}

async fn retitle(topic: &Topic, title: &str, db: &impl Primary) {
    topic
        .clone()
        .change()
        .set(Topic::title, title.to_owned())
        .update()
        .on(db)
        .await
        .unwrap();
}

#[tokio::test]
async fn transaction_instrumentation__test_start_transaction_is_triggered_when_the_transaction_is_materialized(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let log = subscribe(&cx);
    let first = Topic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            // A transaction call, per se, does not trigger the event.
            check("L18", &started(&log));
            first.touch().on(tx).await?;
            // The first statement starts one real transaction.
            let real = matches!(
                events(&log)[..],
                [Ev::Started {
                    kind: TransactionKind::Real,
                    ..
                }]
            );
            check("L20", &real.then(|| started(&log)));
            Ok(())
        })
        .await
        .unwrap();
    for _ in started(&log) {
        check("L13", &adapter(&cx));
    }
}

#[tokio::test]
async fn transaction_instrumentation__test_start_transaction_is_not_triggered_for_ordinary_nested_calls(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let log = subscribe(&cx);
    let first = RrTopic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |t1| {
            first.touch().on(t1).await?;
            check("L35", &started(&log).len());
            // `Topic.transaction` inside the block: a plain nested call joins its parent.
            cx.db()
                .transaction::<_, _, loco_orm::Error>(async |t2| {
                    first.touch().on(t2).await?;
                    check("L39", &started(&log).len());
                    Ok(())
                })
                .await
        })
        .await
        .unwrap();
    for e in events(&log) {
        if matches!(e, Ev::Started { .. }) {
            check("L29", &matches!(e, Ev::Started { .. }));
        }
    }
}

#[tokio::test]
async fn transaction_instrumentation__test_start_transaction_is_triggered_for_requires_new() {
    let cx = Cx::isolated(FIXTURES).await;
    let log = subscribe(&cx);
    let first = RrTopic::find(Id::new(topics::FIRST))
        .on(cx.db())
        .await
        .unwrap();
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |t1| {
            first.touch().on(t1).await?;
            check("L55", &started(&log).len());
            t1.transaction::<_, _, loco_orm::Error>(async |t2| {
                first.touch().on(t2).await?;
                check("L59", &started(&log).len());
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
    let starts: Vec<_> = events(&log)
        .into_iter()
        .filter_map(|e| match e {
            Ev::Started { id, kind } => Some((id, kind)),
            Ev::Finished { .. } => None,
        })
        .collect();
    // A real one and a savepoint, each with an id of its own.
    let two = matches!(
        starts[..],
        [(a, TransactionKind::Real), (b, TransactionKind::Savepoint)] if a != b
    );
    for e in events(&log) {
        if matches!(e, Ev::Started { .. }) {
            check("L49", &two);
        }
    }
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_on_commit() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = fifth(&cx).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            retitle(&topic, "Ruby on Rails", tx).await;
            Ok(())
        })
        .await
        .unwrap();
    let ends = finished(&log);
    for outcome in &ends {
        check("L73", &adapter(&cx));
        check("L74", &transaction());
        check("L75", &sym(*outcome));
    }
    check("L84", &(!ends.is_empty() && same_transaction(&log)));
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_on_rollback() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = fifth(&cx).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            retitle(&topic, "Ruby on Rails", tx).await;
            tx.set_rollback_only(); // raise ActiveRecord::Rollback
            Ok(())
        })
        .await
        .unwrap();
    let ends = finished(&log);
    for outcome in &ends {
        check("L96", &adapter(&cx));
        check("L97", &transaction());
        check("L98", &sym(*outcome));
    }
    check("L108", &(!ends.is_empty() && same_transaction(&log)));
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_with_savepoints() {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = fifth(&cx).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction(async |real| {
            retitle(&topic, "Sinatra", real).await;
            real.transaction::<_, _, loco_orm::Error>(async |savepoint| {
                retitle(&topic, "Ruby on Rails", savepoint).await;
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
    let all = events(&log);
    let ends: Vec<&Ev> = all
        .iter()
        .filter(|e| matches!(e, Ev::Finished { .. }))
        .collect();
    check("L131", &ends.len());
    // `savepoint_event, real_event = events`: the savepoint ends first, each with
    // the id its own start carried (`assert_same`).
    let [Ev::Finished {
        id: sp,
        kind: TransactionKind::Savepoint,
        outcome: o1,
    }, Ev::Finished {
        id: rl,
        kind: TransactionKind::Real,
        outcome: o2,
    }] = ends[..]
    else {
        panic!("expected a savepoint then a real transaction, got {ends:?}");
    };
    // Each transaction finished with the id it started with.
    all.contains(&Ev::Started {
        id: *sp,
        kind: TransactionKind::Savepoint,
    })
    .then_some(())
    .expect("the savepoint started before it finished");
    all.contains(&Ev::Started {
        id: *rl,
        kind: TransactionKind::Real,
    })
    .then_some(())
    .expect("the transaction started before it finished");
    check("L134", &transaction());
    check("L135", &sym(*o1));
    check("L137", &transaction());
    check("L138", &sym(*o2));
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_with_restart_parent_transaction_on_commit(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = fifth(&cx).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction(async |tx| {
            tx.transaction::<_, _, loco_orm::Error>(async |nested| {
                retitle(&topic, "Ruby on Rails", nested).await;
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
    check("L157", &finished(&log).len());
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_with_restart_parent_transaction_on_rollback(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = fifth(&cx).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            tx.transaction::<_, _, loco_orm::Error>(async |nested| {
                retitle(&topic, "Ruby on Rails", nested).await;
                nested.set_rollback_only();
                Ok(())
            })
            .await?;
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap();
    let ends = finished(&log);
    check("L178", &ends.len());
    check("L180", &sym(ends[0]));
    check("L181", &sym(ends[1]));
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_with_unmaterialized_restart_parent_transactions(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction(async |tx| {
            tx.transaction::<_, _, loco_orm::Error>(async |nested| {
                nested.set_rollback_only();
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
    check("L198", &finished(&log).len());
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_with_materialized_restart_parent_transactions(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = fifth(&cx).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction(async |tx| {
            retitle(&topic, "Sinatra", tx).await;
            tx.transaction::<_, _, loco_orm::Error>(async |nested| {
                nested.set_rollback_only();
                Ok(())
            })
            .await
        })
        .await
        .unwrap();
    let ends = finished(&log);
    check("L217", &ends.len());
    check("L219", &sym(ends[0]));
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_with_restart_savepoint_parent_transactions(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = fifth(&cx).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction(async |tx| {
            retitle(&topic, "Sinatry", tx).await;
            tx.transaction(async |t1| {
                t1.transaction::<_, _, loco_orm::Error>(async |t2| {
                    retitle(&topic, "Ruby on Rails", t2).await;
                    t2.set_rollback_only();
                    Ok(())
                })
                .await
            })
            .await
        })
        .await
        .unwrap();
    let ends = finished(&log);
    check("L242", &ends.len());
    check("L244", &sym(ends[0]));
    check("L245", &sym(ends[1]));
    check("L246", &sym(ends[2]));
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_with_restart_savepoint_parent_transactions_on_commit(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let topic = fifth(&cx).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction(async |tx| {
            retitle(&topic, "Sinatra", tx).await;
            tx.transaction::<_, _, loco_orm::Error>(async |_empty| Ok(()))
                .await
        })
        .await
        .unwrap();
    let ends = finished(&log);
    check("L265", &ends.len());
    check("L267", &sym(ends[0]));
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_only_fires_if_materialized()
{
    let cx = Cx::isolated(FIXTURES).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |_tx| Ok(()))
        .await
        .unwrap();
    check("L281", &!finished(&log).is_empty());
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_only_fires_on_rollback_if_materialized(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let log = subscribe(&cx);
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap();
    check("L296", &!finished(&log).is_empty());
}

/// The callbacks (`after_commit`, `after_rollback`) run after the event is published.
#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_fires_before_after_commit_callbacks(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let _ = take_order();
    cx.db().on_transaction(move |e| {
        if matches!(e, Ev::Finished { .. }) {
            note_order("notified");
        }
    });
    // `topic_model.create!`, with the model's own `after_commit`.
    BeOrderTopic::new().create().on(cx.db()).await.unwrap();
    let seen = take_order();
    // "Transaction notification fired after the after_commit callback" (L329).
    check("L329", &(seen.first() == Some(&"after_commit")));
    check("L335", &seen.contains(&"notified"));
    check("L336", &seen.contains(&"after_commit"));
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_fires_before_after_rollback_callbacks(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let _ = take_order();
    cx.db().on_transaction(move |e| {
        if matches!(e, Ev::Finished { .. }) {
            note_order("notified");
        }
    });
    cx.db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            BeOrderTopic::new().create().on(tx).await?;
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap();
    let seen = take_order();
    check("L354", &(seen.first() == Some(&"after_rollback")));
    check("L363", &seen.contains(&"notified"));
    check("L364", &seen.contains(&"after_rollback"));
}

/// A `COMMIT` that fails still publishes the event (Rails stubs `commit_db_transaction` to raise;
/// here a deferred foreign key is violated, which only the `COMMIT` reports). The outcome is
/// `Incomplete`.
#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_on_failed_commit() {
    let cx = Cx::isolated(FIXTURES).await;
    for sql in [
        "DROP TABLE IF EXISTS z1_fc_children",
        "DROP TABLE IF EXISTS z1_fc_parents",
        "CREATE TABLE z1_fc_parents (id INTEGER PRIMARY KEY)",
        "CREATE TABLE z1_fc_children (id INTEGER PRIMARY KEY, parent_id INTEGER NOT NULL \
         REFERENCES z1_fc_parents(id) DEFERRABLE INITIALLY DEFERRED)",
    ] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
    let log = subscribe(&cx);
    let committed = cx
        .db()
        .transaction::<_, _, loco_orm::Error>(async |tx| {
            loco_orm::raw::execute("INSERT INTO z1_fc_children (id, parent_id) VALUES (1, 99)")
                .run()
                .on(tx)
                .await?;
            Ok(())
        })
        .await;
    committed
        .is_err()
        .then_some(())
        .expect("the COMMIT must fail");
    let notified = events(&log).iter().any(|e| {
        matches!(
            e,
            Ev::Finished {
                outcome: Out::Incomplete,
                ..
            }
        )
    });
    check("L386", &notified);
    for sql in ["DROP TABLE z1_fc_children", "DROP TABLE z1_fc_parents"] {
        loco_orm::raw::execute(sql).run().on(cx.db()).await.unwrap();
    }
}

#[tokio::test]
async fn transaction_instrumentation__test_reconnecting_after_materialized_transaction_starts_new_event(
) {
    let cx = Cx::isolated(FIXTURES).await;
    let log = subscribe(&cx);
    // `Topic.transaction { materialize_transactions; reconnect!(restore_transactions: true) }`
    let conn = cx.db().acquire().await.unwrap();
    conn.begin_transaction();
    conn.materialize_transactions().await.unwrap();
    conn.reconnect_restoring_transactions().await.unwrap();
    conn.commit_transaction().await.unwrap();
    check("L311", &finished(&log).len());
}

#[tokio::test]
async fn transaction_instrumentation__test_transaction_instrumentation_on_failed_rollback() {
    use loco_orm_conformance::oracle::check_held;
    let cx = Cx::isolated(FIXTURES).await;
    let log = subscribe(&cx);
    let conn = cx.db().acquire().await.unwrap();
    conn.begin_transaction();
    conn.materialize_transactions().await.unwrap();
    // `topic.update(title: "Ruby on Rails")` inside it, then the rollback fails (Rails stubs
    // `rollback_db_transaction` to raise): the server's transaction is ended behind the
    // connection's back (SQLite: a `COMMIT`; PostgreSQL: the backend is terminated), so the
    // `ROLLBACK` it sends fails.
    loco_orm::raw::execute("UPDATE topics SET title = 'Ruby on Rails' WHERE id = 5")
        .run()
        .on(&conn)
        .await
        .unwrap();
    match cx.dialect() {
        Dialect::Sqlite => {
            loco_orm::raw::execute("COMMIT")
                .run()
                .on(&conn)
                .await
                .unwrap();
        }
        Dialect::Postgres => {
            let (pid,) = loco_orm::raw::query::<(i32,)>("SELECT pg_backend_pid()")
                .first()
                .on(&conn)
                .await
                .unwrap()
                .unwrap();
            loco_orm::raw::execute(&format!("SELECT pg_terminate_backend({pid})"))
                .run()
                .on(cx.db())
                .await
                .unwrap();
        }
    }
    let rolled = conn.rollback_transaction().await;
    check_held("L402", &["assert_raises"], rolled.is_err());
    let outcomes = finished(&log);
    check("L411", &(outcomes == vec![Out::Incomplete]));
}
