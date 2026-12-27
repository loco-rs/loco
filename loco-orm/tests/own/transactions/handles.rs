//! What a database handle can be told, and the handles made from it: held connections, replicas, roles.

use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryLogs, Tag};
use loco_orm::warnings::{WarningAction, WarningPolicy};
use loco_orm::{
    now, CallbackPhase, ConnectOptions, Current, Db, DeprecatedAssociations, DeprecationMode,
    Dialect, Error, Executor, FixedClock, Isolation, Role, StrictLoadingAction, TransactionEvent,
    TransactionOutcome, TxOptions,
};

use super::{common, count, dbs, run, statements, targets, File, Log};

#[model(table_name = "rows_of")]
#[has_many(notes: Note, foreign_key = row_id)]
#[has_many(old_notes: Note, foreign_key = row_id, deprecated)]
pub struct Entry {
    pub id: Id<Entry>,
    pub title: Option<String>,
}

#[model(table_name = "own_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub row_id: Option<Id<Entry>>,
}

async fn notes(db: &Db) {
    let id = match db.dialect() {
        Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
        _ => "INTEGER PRIMARY KEY",
    };
    run(
        db,
        &format!("CREATE TABLE own_notes (id {id}, row_id BIGINT)"),
    )
    .await;
}

const ADD: &str = "INSERT INTO rows_of (title) VALUES ('x')";

fn long_ago() -> Timestamp {
    Timestamp::from_timestamp(86_400, 0).unwrap()
}

/// `raw_connection().execute` answers how many rows it changed.
#[tokio::test]
async fn a_raw_connection_counts_the_rows_it_changed() {
    for db in dbs("own_hd_raw").await {
        let three = "INSERT INTO rows_of (title) VALUES ('a'), ('b'), ('c')";
        assert_eq!(db.raw_connection().execute(three).await.unwrap(), 3);
        let none = "DELETE FROM rows_of WHERE title = 'z'";
        assert_eq!(db.raw_connection().execute(none).await.unwrap(), 0);
        let tx = db.begin().await.unwrap();
        let raw = tx.raw_connection().await.unwrap();
        assert_eq!(raw.execute("DELETE FROM rows_of").await.unwrap(), 3);
        tx.rollback().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 3);
        db.close().await;
    }
}

/// Rails `enable_lazy_transactions!` after `disable_lazy_transactions!`: an empty transaction sends nothing again.
#[tokio::test]
async fn empty_transactions_are_sent_only_while_lazy_ones_are_off() {
    for db in dbs("own_hd_lazy").await {
        let sent = statements(&db);
        let empty = async || {
            db.transaction::<_, _, Error>(async |_| Ok(()))
                .await
                .unwrap()
        };
        empty().await;
        assert_eq!(sent.count("BEGIN"), 0);
        let _raw = db.raw_connection();
        empty().await;
        assert_eq!(sent.count("BEGIN"), 1, "{:?}", sent.all());
        db.enable_lazy_transactions();
        empty().await;
        assert_eq!(sent.count("BEGIN"), 1, "{:?}", sent.all());
        db.close().await;
    }
}

/// Statements can run beside each other only on a pool of several connections to a shared database.
#[tokio::test]
async fn concurrent_connections_need_a_shared_database_and_a_pool() {
    let file = File::new("concurrent");
    let mut cases = vec![
        (
            ConnectOptions::new("sqlite::memory:").max_connections(4),
            false,
        ),
        (ConnectOptions::new(file.url()).max_connections(1), false),
        (ConnectOptions::new(file.url()).max_connections(2), true),
    ];
    for options in targets("own_hd_conc").await.into_iter().skip(1) {
        cases.push((options.clone().max_connections(1), false));
        cases.push((options.max_connections(2), true));
    }
    for (options, concurrent) in cases {
        let db = Db::connect_with(options).await.unwrap();
        assert_eq!(db.supports_concurrent_connections(), concurrent, "{db:?}");
        if concurrent {
            let pin = db.pinned().await.unwrap();
            assert!(!pin.supports_concurrent_connections(), "one connection");
            pin.unpin().await.unwrap();
        }
        db.close().await;
    }
}

/// PostgreSQL: what a `WARNING` does is the policy's to say, and setting one answers with the one before.
#[tokio::test]
async fn a_warning_policy_can_be_set_and_put_back() {
    let Some(db) = common::pg("own_hd_warn").await else {
        return;
    };
    let warn = "DO $$ BEGIN RAISE WARNING 'careful'; END $$";
    raw::execute(warn).run().on(&db).await.unwrap();
    let before = db.warnings(WarningPolicy::new(WarningAction::Raise));
    let raised = raw::execute(warn).run().on(&db).await.unwrap_err();
    assert!(raised.to_string().contains("careful"), "{raised}");
    let raising = db.warnings(before);
    raw::execute(warn).run().on(&db).await.unwrap();
    db.warnings(raising);
    assert!(raw::execute(warn).run().on(&db).await.is_err());
    db.close().await;
}

/// `on_statement_with_cached` also hears of the reads the query cache answered.
#[tokio::test]
async fn an_observer_can_hear_of_cached_reads() {
    for db in dbs("own_hd_cached").await {
        let (all, sent) = (Log::default(), statements(&db));
        let to = all.clone();
        db.on_statement_with_cached(move |event| to.push(format!("{}", event.cached())));
        let cached = db.query_cache();
        Entry::query().all().on(&cached).await.unwrap();
        Entry::query().all().on(&cached).await.unwrap();
        assert_eq!(all.all(), ["false", "true"]);
        assert_eq!(sent.all().len(), 1);
        db.close().await;
    }
}

/// `on_deprecated_association` hears of each use, with the association named; how it is reported can be read back.
#[tokio::test]
async fn a_deprecated_association_is_reported_to_the_observer() {
    for db in dbs("own_hd_dep").await {
        notes(&db).await;
        let entry = Entry::new().create().on(&db).await.unwrap();
        let seen = Log::default();
        let to = seen.clone();
        db.on_deprecated_association(move |used, message| {
            to.push(format!(
                "{} {}",
                used.association,
                message.contains("old_notes")
            ));
        });
        assert_eq!(db.deprecated_associations().mode, DeprecationMode::Warn);
        entry.related(Entry::notes).all().on(&db).await.unwrap();
        entry.related(Entry::old_notes).all().on(&db).await.unwrap();
        assert_eq!(seen.all(), ["old_notes true"]);
        db.set_deprecated_associations(DeprecatedAssociations::mode(DeprecationMode::Raise));
        assert_eq!(db.deprecated_associations().mode, DeprecationMode::Raise);
        db.close().await;
    }
}

/// A strict-loading violation raises, or is only logged: then the read runs and the observer hears of it.
#[tokio::test]
async fn a_strict_loading_violation_raises_or_is_logged() {
    for db in dbs("own_hd_strict").await {
        notes(&db).await;
        Entry::new().create().on(&db).await.unwrap();
        let seen = Log::default();
        let to = seen.clone();
        db.on_strict_loading_violation(move |e| to.push(e.message()));
        assert_eq!(
            db.action_on_strict_loading_violation(),
            StrictLoadingAction::Raise
        );
        let entry = Entry::query()
            .strict_loading()
            .first()
            .on(&db)
            .await
            .unwrap();
        let entry = entry.unwrap();
        let refused = entry.related(Entry::notes).all().on(&db).await;
        assert!(matches!(refused, Err(Error::StrictLoading { .. })));
        assert!(seen.all().is_empty());
        db.set_action_on_strict_loading_violation(StrictLoadingAction::Log);
        assert_eq!(
            db.action_on_strict_loading_violation(),
            StrictLoadingAction::Log
        );
        assert!(entry
            .related(Entry::notes)
            .all()
            .on(&db)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(seen.all().len(), 1);
        assert!(seen.all()[0].contains("notes"), "{:?}", seen.all());
        db.set_action_on_strict_loading_violation(StrictLoadingAction::Raise);
        assert!(entry.related(Entry::notes).all().on(&db).await.is_err());
        db.close().await;
    }
}

/// A callback set on the running app can be skipped by name, or all of them put back as the code has them.
#[tokio::test]
async fn callbacks_set_at_run_time_can_be_skipped_and_reset() {
    for db in dbs("own_hd_callbacks").await {
        let seen = Log::default();
        for name in ["one", "two"] {
            let to = seen.clone();
            db.set_callback::<Entry>(CallbackPhase::AfterCommit, name, None, move |_, _| {
                to.push(name);
            });
        }
        let ran = async || {
            let from = seen.all().len();
            Entry::new().create().on(&db).await.unwrap();
            let mut ran = seen.all().split_off(from);
            ran.sort();
            ran
        };
        assert_eq!(ran().await, ["one", "two"]);
        db.skip_callback::<Entry>(CallbackPhase::AfterCommit, "one");
        assert_eq!(ran().await, ["two"]);
        db.reset_callbacks();
        assert!(ran().await.is_empty());
        db.close().await;
    }
}

/// Rails `run_after_transaction_callbacks_in_order_defined`.
#[tokio::test]
async fn commit_callbacks_run_in_either_order() {
    for db in dbs("own_hd_order").await {
        let seen = Log::default();
        for name in ["one", "two"] {
            let to = seen.clone();
            db.set_callback::<Entry>(CallbackPhase::AfterCommit, name, None, move |_, _| {
                to.push(name);
            });
        }
        for (in_order, want) in [(true, ["one", "two"]), (false, ["two", "one"])] {
            db.set_run_after_transaction_callbacks_in_order_defined(in_order);
            let from = seen.all().len();
            Entry::new().create().on(&db).await.unwrap();
            assert_eq!(seen.all().split_off(from), want, "in order: {in_order}");
        }
        db.close().await;
    }
}

/// PostgreSQL: a handle with a default isolation runs its transactions and its single writes at that level.
#[tokio::test]
async fn a_handle_can_have_a_default_isolation() {
    for db in dbs("own_hd_iso").await {
        assert_eq!(db.default_isolation(), None);
        let made = db.with_default_isolation(Isolation::Serializable);
        if db.dialect() == Dialect::Sqlite {
            let refused = made.map(|_| ()).unwrap_err();
            assert!(
                matches!(refused, Error::TransactionIsolation(_)),
                "{refused}"
            );
            db.close().await;
            continue;
        }
        let strict = made.unwrap();
        assert_eq!(strict.default_isolation(), Some(Isolation::Serializable));
        assert_eq!(db.default_isolation(), None);
        let level = "SELECT current_setting('transaction_isolation')";
        let tx = strict.begin().await.unwrap();
        let inside = raw::query::<(String,)>(level).one().on(&tx).await.unwrap();
        assert_eq!(inside.0, "serializable");
        tx.rollback().await.unwrap();
        // The title is the level the write itself ran at.
        let sql = "INSERT INTO rows_of (title) VALUES (current_setting('transaction_isolation'))";
        run(&strict, sql).await;
        run(&db, sql).await;
        let titles = raw::query::<(String,)>("SELECT title FROM rows_of ORDER BY id");
        let titles = titles.all().on(&db).await.unwrap();
        assert_eq!(
            titles,
            [("serializable".to_owned(),), ("read committed".to_owned(),)]
        );
        // Inside a scope of the handle, the free functions use the level too.
        let inside = strict
            .scope(async {
                loco_orm::transaction::<_, _, Error>(async |tx| {
                    Ok(raw::query::<(String,)>(level).one().on(tx).await?.0)
                })
                .await
            })
            .await;
        assert_eq!(inside.unwrap(), "serializable");
        db.close().await;
    }
}

/// `ping` reaches the database.
#[tokio::test]
async fn a_ping_of_a_closed_pool_fails() {
    for db in dbs("own_hd_ping").await {
        db.ping().await.unwrap();
        db.close().await;
        assert!(db.ping().await.is_err());
    }
}

/// A pool says how many of its connections are in use, and closes the idle ones when asked, but those to keep.
#[tokio::test]
async fn idle_connections_can_be_closed() {
    let file = File::new("idle");
    let replica = File::new("idle-replica");
    let options = ConnectOptions::new(file.url())
        .max_connections(3)
        .replica_url(replica.url());
    let mut all = vec![options];
    if let Some(options) = targets("own_hd_idle")
        .await
        .pop()
        .filter(|_| common::pg_server_url().is_ok())
    {
        all.push(
            options
                .max_connections(3)
                .replica_url(common::pg_server_url().unwrap()),
        );
    }
    for options in all {
        let db = Db::connect_with(options).await.unwrap();
        let held = [
            db.acquire().await.unwrap(),
            db.acquire().await.unwrap(),
            db.acquire().await.unwrap(),
        ];
        assert_eq!(db.pool_status().busy(), 3);
        drop(held);
        raw::query::<(i64,)>("SELECT CAST(1 AS bigint)")
            .one()
            .on(&db.replica())
            .await
            .unwrap();
        let status = db.pool_status();
        assert_eq!((status.size, status.idle, status.busy()), (3, 3, 0));
        assert_eq!(db.replica_pool_status().unwrap().size, 1);
        // Two of the three, and none of the replica's one.
        assert_eq!(db.flush_idle(1).await, 2);
        assert_eq!(db.pool_status().size, 1);
        assert_eq!(db.flush_idle(1).await, 0);
        // One of each.
        assert_eq!(db.flush_idle(0).await, 2);
        assert_eq!(db.replica_pool_status().unwrap().size, 0);
        db.close().await;
    }
}

/// A database with a replica has two pools, and they are told apart.
#[tokio::test]
async fn the_replica_has_a_pool_id_of_its_own() {
    let file = File::new("pool-id");
    let other = Db::connect(&file.url()).await.unwrap();
    assert_eq!(other.pool_id(Role::Writing), other.pool_id(Role::Reading));
    let options = ConnectOptions::new(file.url()).replica_url(file.url());
    let db = Db::connect_with(options).await.unwrap();
    assert_ne!(db.pool_id(Role::Writing), db.pool_id(Role::Reading));
    assert_ne!(db.pool_id(Role::Writing), other.pool_id(Role::Writing));
    assert_eq!(db.pool_id(Role::Reading), db.clone().pool_id(Role::Reading));
    db.close().await;
    other.close().await;
}

/// A connection in use cannot be leased again; an idle one can.
#[tokio::test]
async fn a_leased_connection_cannot_be_leased() {
    for options in targets("own_hd_lease").await {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        run(&db, "SELECT 1").await;
        let id = db.connection_pool().connections()[0].id;
        db.lease_slot(id).unwrap();
        let held = db.acquire().await.unwrap();
        let refused = db.lease_slot(id).unwrap_err();
        assert!(refused.to_string().contains("already leased"), "{refused}");
        db.lease_slot(id + 1).unwrap();
        drop(held);
        db.close().await;
    }
}

/// `clear_query_logs` stops the comments on statements.
#[tokio::test]
async fn query_logs_can_be_switched_off_again() {
    for db in dbs("own_hd_logs").await {
        let sent = statements(&db);
        db.set_query_logs(QueryLogs::new().application("shop").tag(Tag::Application));
        Entry::query().all().on(&db).await.unwrap();
        db.clear_query_logs();
        Entry::query().all().on(&db).await.unwrap();
        let sent = sent.all();
        assert!(
            sent[0].contains("shop") && !sent[1].contains("shop"),
            "{sent:?}"
        );
        db.close().await;
    }
}

/// `reset_column_information` forgets the columns read before.
#[tokio::test]
async fn columns_are_read_again_after_a_reset() {
    for db in dbs("own_hd_columns").await {
        let columns = async || db.columns_hash("rows_of").await.unwrap().len();
        assert_eq!(columns().await, 2);
        run(&db, "ALTER TABLE rows_of ADD COLUMN extra TEXT").await;
        db.reset_column_information("rows_of");
        assert_eq!(columns().await, 3);
        db.close().await;
    }
}

/// The clock of a pool is the clock of everything made from it, `loco_orm::now()` in its scope included.
#[tokio::test]
async fn every_handle_tells_the_time_of_its_pool() {
    for options in targets("own_hd_clock").await {
        let db = Db::connect_with(options.max_connections(1).clock(FixedClock(long_ago())))
            .await
            .unwrap();
        assert_eq!(db.replica().now(), long_ago());
        assert_eq!(db.connected_to(Role::Reading).now(), long_ago());
        assert_eq!(db.scope(async { now() }).await.unwrap(), long_ago());
        let connection = db.acquire().await.unwrap();
        assert_eq!(connection.now(), long_ago());
        drop(connection);
        db.close().await;
    }
    assert!(now().is_err(), "no database in scope");
}

/// Statements on a replica are heard by the observers of the pool; a replica streams reads and refuses a write.
#[tokio::test]
async fn a_replica_streams_reads_and_refuses_writes() {
    for db in dbs("own_hd_replica").await {
        run(&db, ADD).await;
        let sent = statements(&db);
        let replica = db.replica();
        let found = Entry::query().all().on(&replica).await.unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(sent.all().len(), 1);
        let mut rows = Entry::query().stream().on(&replica).await.unwrap();
        assert!(rows.next().await.unwrap().unwrap().title.is_some());
        drop(rows);
        let taken = raw::query::<(i64,)>("DELETE FROM rows_of RETURNING id");
        let refused = taken.all().on(&replica).await.unwrap_err();
        assert!(matches!(refused, Error::ReadOnly { .. }), "{refused}");
        assert_eq!(count(&db, "rows_of").await, 1);
        db.close().await;
    }
}

/// A held connection says how long ago it was used and whether it was checked since.
#[tokio::test]
async fn a_held_connection_knows_its_last_use() {
    for options in targets("own_hd_held").await {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        let connection = db.acquire().await.unwrap();
        connection.verify().await.unwrap();
        assert!(connection.is_verified());
        connection.set_last_activity_ago(Duration::from_secs(30));
        let ago = connection.seconds_since_last_activity().unwrap();
        assert!((30.0..40.0).contains(&ago), "{ago}");
        raw::execute("SELECT 1")
            .run()
            .on(&connection)
            .await
            .unwrap();
        let ago = connection.seconds_since_last_activity().unwrap();
        assert!((0.0..20.0).contains(&ago), "{ago}");
        connection.clean();
        assert!(!connection.is_verified());
        drop(connection);
        db.close().await;
    }
}

/// `raw_transaction_open` asks the connection itself: a transaction counts once its `BEGIN` was sent.
#[tokio::test]
async fn a_held_connection_knows_whether_begin_was_sent() {
    for db in dbs("own_hd_open").await {
        let connection = db.acquire().await.unwrap();
        connection.begin_transaction();
        assert!(connection.transaction_open());
        assert!(!connection.raw_transaction_open().await);
        connection.materialize_transactions().await.unwrap();
        assert!(connection.raw_transaction_open().await);
        connection.rollback_transaction().await.unwrap();
        assert!(!connection.raw_transaction_open().await && !connection.transaction_open());
        drop(connection);
        db.close().await;
    }
}

/// PostgreSQL: a transaction that wrote nothing survives the loss of its connection, one that wrote does not.
#[tokio::test]
async fn a_clean_transaction_is_restored_on_a_new_connection() {
    let Some(options) = targets("own_hd_restore").await.into_iter().nth(1) else {
        return;
    };
    let db = Db::connect_with(options.max_connections(2)).await.unwrap();
    run(
        &db,
        "CREATE TABLE rows_of (id BIGSERIAL PRIMARY KEY, title TEXT)",
    )
    .await;
    let admin = db.acquire().await.unwrap();
    for survives in [true, false] {
        let connection = db.acquire().await.unwrap();
        connection.begin_transaction();
        if !survives {
            raw::execute(ADD).run().on(&connection).await.unwrap();
        }
        let pid = raw::query::<(i32,)>("SELECT pg_backend_pid()").one();
        let pid = pid.on(&connection).await.unwrap().0;
        raw::query::<(bool,)>("SELECT pg_terminate_backend($1, 5000)")
            .bind(pid)
            .one()
            .on(&admin)
            .await
            .unwrap();
        let verified = connection.verify().await;
        assert_eq!(verified.is_ok(), survives, "{verified:?}");
        assert_eq!(connection.transaction_open(), survives);
        assert_eq!(connection.raw_transaction_open().await, survives);
        if survives {
            connection.rollback_transaction().await.unwrap();
        }
        connection.retire().await;
    }
    drop(admin);
    db.close().await;
}

/// `reconnect` ends an open transaction; `reconnect_restoring_transactions` opens it again, and its event ends as a
/// restart.
#[tokio::test]
async fn a_reconnect_can_open_the_transaction_again() {
    for db in dbs("own_hd_reconnect").await {
        let events = Log::default();
        let to = events.clone();
        db.on_transaction(move |event| {
            to.push(match event {
                TransactionEvent::Started { .. } => "start",
                TransactionEvent::Finished {
                    outcome: TransactionOutcome::Restart,
                    ..
                } => "restart",
                TransactionEvent::Finished {
                    outcome: TransactionOutcome::Rollback,
                    ..
                } => "rollback",
                TransactionEvent::Finished { .. } => "other",
            });
        });
        for sent in [true, false] {
            let connection = db.acquire().await.unwrap();
            connection.begin_transaction();
            if sent {
                raw::execute("SELECT 1")
                    .run()
                    .on(&connection)
                    .await
                    .unwrap();
            }
            let from = events.all().len();
            connection.reconnect_restoring_transactions().await.unwrap();
            assert!(connection.transaction_open());
            assert_eq!(connection.raw_transaction_open().await, sent);
            assert_eq!(events.all()[from..].contains(&"restart".to_owned()), sent);
            connection.rollback_transaction().await.unwrap();
            assert!(!connection.raw_transaction_open().await);

            connection.begin_transaction();
            raw::execute("SELECT 1")
                .run()
                .on(&connection)
                .await
                .unwrap();
            connection.reconnect().await.unwrap();
            assert!(!connection.transaction_open());
            assert!(!connection.raw_transaction_open().await);
            drop(connection);
        }
        db.close().await;
    }
}

/// A connection that was disconnected opens itself again for the next statement, or when asked.
#[tokio::test]
async fn a_disconnected_connection_comes_back() {
    let file = File::new("revive");
    let mut all = vec![ConnectOptions::new(file.url())];
    all.extend(targets("own_hd_revive").await.into_iter().skip(1));
    for options in all {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        let connection = db.acquire().await.unwrap();
        assert!(connection.is_active().await);
        connection.disconnect().await;
        assert!(!connection.is_active().await);
        raw::execute("SELECT 1")
            .run()
            .on(&connection)
            .await
            .unwrap();
        connection.disconnect().await;
        connection.reconnect().await.unwrap();
        assert!(connection.is_active().await);
        raw::execute("SELECT 1")
            .run()
            .on(&connection)
            .await
            .unwrap();
        drop(connection);
        db.close().await;
    }
}

/// Rails `disconnect!`: what the connection held is gone, and the next statement runs on another one.
#[tokio::test]
async fn a_statement_after_a_disconnect_runs_on_another_connection() {
    let file = File::new("another");
    let mut all = vec![ConnectOptions::new(file.url())];
    all.extend(targets("own_hd_another").await.into_iter().skip(1));
    for options in all {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        run(&db, "CREATE TABLE kept (id integer)").await;
        let connection = db.acquire().await.unwrap();
        let sent = async |sql: &'static str| raw::execute(sql).run().on(&connection).await;
        sent("CREATE TEMPORARY TABLE mine (id integer)")
            .await
            .unwrap();
        connection.disconnect().await;
        sent("SELECT * FROM mine").await.unwrap_err();
        sent("INSERT INTO kept VALUES (1)").await.unwrap();
        drop(connection);
        assert_eq!(count(&db, "kept").await, 1);
        run(&db, "DROP TABLE kept").await;
        db.close().await;
    }
}

/// A connection whose `reconnect!` failed opens for the next statement, on both databases.
#[tokio::test]
async fn a_statement_after_a_failed_reconnect_opens_the_connection() {
    let file = File::new("failed");
    let mut all = vec![ConnectOptions::new(file.url())];
    all.extend(targets("own_hd_failed").await.into_iter().skip(1));
    for options in all {
        let failing = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let asked = failing.clone();
        let options = options.max_connections(1).configure_connection(move || {
            let fail = asked.swap(false, std::sync::atomic::Ordering::SeqCst);
            std::future::ready(if fail {
                Err(Error::Configuration("not now".to_owned()))
            } else {
                Ok(())
            })
        });
        let db = Db::connect_with(options).await.unwrap();
        let connection = db.acquire().await.unwrap();
        for _ in 0..2 {
            connection.disconnect().await;
            failing.store(true, std::sync::atomic::Ordering::SeqCst);
            connection.reconnect().await.unwrap_err();
            assert!(!connection.is_active().await);
            raw::execute("SELECT 1")
                .run()
                .on(&connection)
                .await
                .unwrap();
            assert!(connection.is_active().await);
        }
        drop(connection);
        db.close().await;
    }
}

/// PostgreSQL `set_session_auth`: the connection acts as another role until told otherwise. SQLite has no roles.
#[tokio::test]
async fn a_connection_can_act_as_another_role() {
    for db in dbs("own_hd_auth").await {
        let connection = db.acquire().await.unwrap();
        if db.dialect() == Dialect::Sqlite {
            connection.set_session_auth(Some("anyone")).await.unwrap();
            continue;
        }
        let user = async || {
            let user = raw::query::<(String,)>("SELECT current_user::text").one();
            user.on(&connection).await.unwrap().0
        };
        let me = user().await;
        let sql = "DO $$ BEGIN CREATE ROLE \"own Role\"; EXCEPTION WHEN others THEN NULL; END $$";
        raw::execute(sql).run().on(&connection).await.unwrap();
        connection.set_session_auth(Some("own Role")).await.unwrap();
        assert_eq!(user().await, "own Role");
        connection.set_session_auth(None).await.unwrap();
        assert_eq!(user().await, me);
        raw::execute("DROP ROLE \"own Role\"")
            .run()
            .on(&connection)
            .await
            .unwrap();
        drop(connection);
        db.close().await;
    }
}

/// `Current` is the transaction in scope: what it is given waits for the end of it.
#[tokio::test]
async fn the_current_transaction_takes_callbacks() {
    for db in dbs("own_hd_current").await {
        for commit in [true, false] {
            let log = Log::default();
            let tx = db.begin().await.unwrap();
            tx.scope(async {
                let current = Current::get().unwrap();
                let (yes, no) = (log.clone(), log.clone());
                current.after_commit(move || yes.push("committed"));
                current.after_rollback(move || no.push("rolled back"));
                assert!(Current::db().is_some());
                assert!(!current.__refuses_writes());
                run_in_scope().await;
            })
            .await;
            assert!(log.all().is_empty());
            if commit {
                tx.commit().await.unwrap();
            } else {
                tx.rollback().await.unwrap();
            }
            assert_eq!(
                log.all(),
                [if commit { "committed" } else { "rolled back" }]
            );
        }
        assert_eq!(count(&db, "rows_of").await, 1);
        assert!(Current::db().is_none());
        db.close().await;
    }
}

async fn run_in_scope() {
    raw::execute(ADD).run().await.unwrap();
}

/// A nested block that asks for a savepoint is one level deeper than the block it is in, whoever opens it.
#[tokio::test]
async fn savepoints_are_numbered_by_depth() {
    for db in dbs("own_hd_depth").await {
        let sent = statements(&db);
        let names = async |log: &Log| {
            let mut names: Vec<_> = log.all();
            names.retain(|s| s.starts_with("SAVEPOINT"));
            names
        };
        let tx = db.begin().await.unwrap();
        raw::execute(ADD).run().on(&tx).await.unwrap();
        let one = tx.begin_savepoint().await.unwrap();
        raw::execute(ADD).run().on(&one).await.unwrap();
        assert_eq!(one.savepoint_name(), "active_record_1");
        let two = one.begin_savepoint().await.unwrap();
        raw::execute(ADD).run().on(&two).await.unwrap();
        assert_eq!(two.savepoint_name(), "active_record_2");
        let three = two.begin_savepoint().await.unwrap();
        assert_eq!(three.savepoint_name(), "active_record_3");
        raw::execute(ADD).run().on(&three).await.unwrap();
        three.commit().await.unwrap();
        two.commit().await.unwrap();
        // A named one keeps its name and counts as a level.
        let named = one.savepoint("mine").await.unwrap();
        assert_eq!(named.savepoint_name(), "mine");
        let under = named.begin_savepoint().await.unwrap();
        assert_eq!(under.savepoint_name(), "active_record_3");
        under.commit().await.unwrap();
        named.commit().await.unwrap();
        one.commit().await.unwrap();
        let named = tx.savepoint("top").await.unwrap();
        let under = named.begin_savepoint().await.unwrap();
        assert_eq!(under.savepoint_name(), "active_record_2");
        under.commit().await.unwrap();
        named.commit().await.unwrap();
        tx.commit().await.unwrap();
        let sent = names(&sent).await;
        assert!(sent.len() >= 3, "{sent:?}");
        db.close().await;
    }
}

/// The same through blocks: each `transaction_with` inside a block that is not joinable is a savepoint one deeper.
#[tokio::test]
async fn blocks_inside_blocks_that_cannot_be_joined_are_savepoints() {
    let apart = || TxOptions::new().joinable(false);
    for db in dbs("own_hd_nested").await {
        let sent = statements(&db);
        db.transaction_with::<_, _, Error>(apart(), async |tx| {
            run_on(tx).await?;
            tx.transaction_with::<_, _, Error>(apart(), async |one| {
                assert!(!one.is_joinable());
                run_on(one).await?;
                one.transaction_with::<_, _, Error>(apart(), async |two| {
                    run_on(two).await?;
                    two.transaction::<_, _, Error>(async |three| run_on(three).await)
                        .await
                })
                .await
            })
            .await
        })
        .await
        .unwrap();
        let mut names = sent.all();
        names.retain(|s| s.starts_with("SAVEPOINT"));
        let want = [1, 2, 3].map(|n| format!("SAVEPOINT loco_sp_{n}"));
        assert_eq!(names, want);
        // And through the scope.
        let from = sent.all().len();
        db.scope(async {
            loco_orm::transaction_with::<_, _, Error>(apart(), async |_| {
                raw::execute(ADD).run().await?;
                loco_orm::transaction_with::<_, _, Error>(apart(), async |_| {
                    raw::execute(ADD).run().await?;
                    loco_orm::transaction::<_, _, Error>(async |_| {
                        raw::execute(ADD).run().await?;
                        Ok(())
                    })
                    .await
                })
                .await
            })
            .await
        })
        .await
        .unwrap();
        let mut names = sent.all().split_off(from);
        names.retain(|s| s.starts_with("SAVEPOINT"));
        assert_eq!(names, want[..2]);
        db.close().await;
    }
}

async fn run_on(on: &impl loco_orm::Primary) -> Result<()> {
    raw::execute(ADD).run().on(on).await.map(|_| ())
}
