//! What a write's own savepoint counts as, and what the database behind a guarded scope refuses.
use std::future::{poll_fn, Future};
use std::task::Poll;

use loco_orm::exec::{after_all_commit, Executor, QueuesCommit};
use loco_orm::integrity::disable_referential_integrity_pinned;
use loco_orm::prelude::*;
use loco_orm::query_logs::{QueryLogs, Tag};
use loco_orm::{raw, Base, Dialect, Registry, Scope, ShardKey, TxOptions};

use super::blocks::enqueue;
use super::guarded::{tables, Club, Member};
use super::{count, dbs, statements, Log};

const ADD: &str = "INSERT INTO rows_of (title) VALUES ('x')";

/// Rails `save` under a transaction nothing joins: the savepoint of the write is the application's transaction,
/// so its jobs go out when it ends. One inside another waits for that one.
#[tokio::test]
async fn the_savepoint_of_a_write_is_one_level_deeper() {
    for db in dbs("own_sc_depth").await {
        let log = Log::default();
        let sent = statements(&db);
        let apart = TxOptions::new().joinable(false);
        let tx = db.begin_with(apart).await.unwrap();
        let outer = tx.__savepoint().await.unwrap().unwrap();
        raw::execute(ADD).run().on(&outer).await.unwrap();
        assert_eq!(outer.savepoint_name(), "active_record_1");
        enqueue(&outer, &log, "outer");
        let inner = outer.__savepoint().await.unwrap().unwrap();
        raw::execute(ADD).run().on(&inner).await.unwrap();
        assert_eq!(inner.savepoint_name(), "active_record_2");
        enqueue(&inner, &log, "inner");
        inner.commit().await.unwrap();
        assert_eq!(log.all(), [""; 0], "sent while the outer write is open");
        outer.commit().await.unwrap();
        assert_eq!(log.all(), ["outer", "inner"]);

        // A block and a write inside it never share a name: undoing the write leaves the block's row.
        let block = tx.begin_savepoint().await.unwrap();
        raw::execute(ADD).run().on(&block).await.unwrap();
        let write = block.__savepoint().await.unwrap().unwrap();
        raw::execute(ADD).run().on(&write).await.unwrap();
        write.rollback().await.unwrap();
        block.commit().await.unwrap();
        tx.commit().await.unwrap();
        let mut names = sent.all();
        names.retain(|s| s.starts_with("SAVEPOINT"));
        let want = [1, 2, 3, 4].map(|n| format!("SAVEPOINT loco_sp_{n}"));
        assert_eq!(names, want);
        assert_eq!(count(&db, "rows_of").await, 3);
        db.close().await;
    }
}

/// Under `while_preventing_writes` the database in scope refuses writes, and so do its transactions and scopes.
#[tokio::test]
async fn the_database_of_a_guarded_scope_refuses_writes() {
    for db in dbs("own_sc_refuses").await {
        assert!(!db.is_preventing_writes());
        let registry = Registry::new().connect(Base::ROOT, ShardKey::DEFAULT, db.clone());
        let scope = Scope::new().preventing_writes(true);
        let routed = registry.route(Base::ROOT, &scope).unwrap();
        let behind = routed.scope(async { Current::db().unwrap() }).await;
        assert!(behind.is_preventing_writes());
        let refused = behind.scope(raw::execute(ADD).run()).await;
        assert!(
            matches!(refused, Err(Error::ReadOnly { .. })),
            "{refused:?}"
        );
        let tx = behind.begin().await.unwrap();
        assert!(tx.is_preventing_writes());
        tx.rollback().await.unwrap();
        let tx = db.begin().await.unwrap();
        assert!(!tx.is_preventing_writes());
        tx.rollback().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 0);
        db.close().await;
    }
}

/// Rails `after_all_transactions_commit`: a savepoint is waited for until its transaction cannot commit any more.
#[tokio::test]
async fn work_waits_for_a_savepoint_that_can_still_commit() {
    for db in dbs("own_sc_all_commit").await {
        let log = Log::default();
        let after = |block: &dyn QueuesCommit, name: &'static str| {
            let log = log.clone();
            after_all_commit(&[block], move || log.push(name));
        };
        let tx = db.begin().await.unwrap();
        let block = tx.begin_savepoint().await.unwrap();
        after(&block, "kept");
        assert_eq!(log.all(), [""; 0]);
        block.commit().await.unwrap();
        tx.commit().await.unwrap();
        assert_eq!(log.all(), ["kept"]);

        if db.dialect() == Dialect::Postgres {
            let tx = db.begin().await.unwrap();
            let block = tx.begin_savepoint().await.unwrap();
            let failed = tx.with_raw_connection(async || Err::<(), _>(Error::Deadlock));
            failed.await.unwrap_err();
            after(&block, "invalidated");
            assert_eq!(log.all(), ["kept", "invalidated"]);
            drop(block);
            tx.rollback().await.unwrap();
        }
        db.close().await;
    }
}

/// The scope a server enters at each poll of a request has its database.
#[tokio::test]
async fn a_task_scope_has_its_database() {
    for db in dbs("own_sc_task").await {
        let scope = db.__task_scope();
        let mut seen = Vec::new();
        for _ in 0..2 {
            scope.__enter(&mut || {
                seen.push(Current::db().map(|d| d.pool_id(loco_orm::Role::Writing)))
            });
        }
        assert_eq!(seen, [Some(db.pool_id(loco_orm::Role::Writing)); 2]);
        assert!(Current::db().is_none());
        db.close().await;
    }
}

/// A transaction opened at one poll of a request is known at the next: a statement that does not name it is refused.
#[tokio::test]
async fn a_task_scope_remembers_an_open_transaction() {
    for db in dbs("own_sc_polls").await {
        let scope = db.__task_scope();
        let mut request = Box::pin(async {
            let tx = db.begin().await.unwrap();
            tokio::task::yield_now().await;
            let refused = raw::execute(ADD).run().await.unwrap_err();
            assert!(matches!(refused, Error::Scope(_)), "{refused:?}");
            raw::execute(ADD).run().on(&tx).await.unwrap();
            tx.commit().await.unwrap();
            raw::execute(ADD).run().await.unwrap();
        });
        poll_fn(|cx| {
            let mut poll = Poll::Pending;
            scope.__enter(&mut || poll = request.as_mut().poll(cx));
            poll
        })
        .await;
        drop(request);
        assert_eq!(count(&db, "rows_of").await, 2);
        db.close().await;
    }
}

/// A write of several statements on a held connection needs a transaction open on it.
#[tokio::test]
async fn a_held_connection_takes_several_statements_only_in_a_transaction() {
    for db in dbs("own_sc_bare").await {
        tables(&db).await;
        let club = Club::new().create().on(&db).await.unwrap();
        let member = || {
            Member::new()
                .set(Member::club_id, club.id)
                .set(Member::name, "Ada")
                .create()
        };
        let pinned = disable_referential_integrity_pinned(&db, async |connection| {
            let refused = member().await.unwrap_err();
            assert!(
                matches!(&refused, Error::Configuration(text) if text.contains("begin_transaction")),
                "{refused:?}"
            );
            assert!(!connection.is_preventing_writes());
            assert!(!connection.no_touching_for::<Club>());
            connection.begin_transaction();
            member().await?;
            connection.commit_transaction().await
        });
        pinned.await.unwrap();
        assert_eq!(count(&db, "own_members").await, 1);
        db.close().await;
    }
}

/// Rails tags every statement of a transaction, its `COMMIT` too.
#[tokio::test]
async fn the_commit_carries_the_query_log_comment() {
    for db in dbs("own_sc_tagged").await {
        let sent = statements(&db);
        for logs in [true, false] {
            if logs {
                db.set_query_logs(QueryLogs::new().application("shop").tag(Tag::Application));
            } else {
                db.clear_query_logs();
            }
            let tx = db.begin().await.unwrap();
            raw::execute(ADD).run().on(&tx).await.unwrap();
            tx.commit().await.unwrap();
            let last = sent.all().pop().unwrap();
            assert!(last.starts_with("COMMIT"), "{last}");
            assert_eq!(last.contains("shop"), logs, "{last}");
        }
        db.close().await;
    }
}
