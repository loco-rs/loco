//! The pool an error names, whatever ran the statement; what an update of nothing sends; and a `BEGIN` nobody waits for.
use std::future::Future;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, AsDbError, ConnectOptions, Db, Dialect, Error, Role, TxOptions};

use super::connections::Line;
use super::{count, dbs, run, statements, targets, File};

/// Rails `error.connection_pool`: a statement on the pool, a held connection, in a transaction or a savepoint, whether
/// the database calls it a violation or not.
#[tokio::test]
async fn an_error_names_the_pool_its_statement_ran_on() {
    for db in dbs("own_rf_pool").await {
        run(&db, "CREATE UNIQUE INDEX only_once ON rows_of (title)").await;
        run(&db, "INSERT INTO rows_of (title) VALUES ('a')").await;
        let number = db.pool_id(Role::Writing);
        let pool = Some(number);
        for sql in [
            "INSERT INTO rows_of (title) VALUES ('a')",
            "INSERT INTO nowhere VALUES (1)",
        ] {
            let of = |out: Result<u64>| out.unwrap_err().connection_pool();
            assert_eq!(of(raw::execute(sql).run().on(&db).await), pool, "{sql}");
            let held = db.acquire().await.unwrap();
            assert_eq!(of(raw::execute(sql).run().on(&held).await), pool, "{sql}");
            drop(held);
            let tx = db.begin().await.unwrap();
            let sp = tx.begin_savepoint().await.unwrap();
            assert_eq!(of(raw::execute(sql).run().on(&sp).await), pool, "{sql}");
            sp.rollback().await.unwrap();
            assert_eq!(of(raw::execute(sql).run().on(&tx).await), pool, "{sql}");
            tx.rollback().await.unwrap();
        }
        // The number is an address: no log shows it.
        let error = raw::execute("INSERT INTO rows_of (title) VALUES ('a')")
            .run()
            .on(&db)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::UniqueViolation(_)));
        assert!(!format!("{error:?}").contains(&number.to_string()));
        db.close().await;
    }
}

/// A caller that got no connection in time is told which pool had none.
#[tokio::test]
async fn a_pool_with_no_connection_names_itself() {
    for options in targets("own_rf_full").await {
        let options = options
            .max_connections(1)
            .acquire_timeout(Duration::from_millis(20));
        let db = Db::connect_with(options).await.unwrap();
        let pool = Some(db.pool_id(Role::Writing));
        let held = db.acquire().await.unwrap();
        let full = raw::execute("SELECT 1").run().on(&db).await.unwrap_err();
        assert!(matches!(full, Error::PoolTimeout { .. }), "{full:?}");
        assert_eq!(full.connection_pool(), pool);
        let full = db.connection_pool().checkout().await.err().unwrap();
        assert_eq!(full.connection_pool(), pool);
        let kept = db.connection_pool().disconnect().await.unwrap_err();
        assert!(matches!(kept, Error::ExclusiveConnectionTimeout { .. }));
        assert_eq!(kept.connection_pool(), pool);
        drop(held);
        db.close().await;
    }
}

/// The savepoint an update has in a transaction it does not join goes out with its first statement: an update of
/// nothing sends none.
#[tokio::test]
async fn an_update_of_nothing_sends_nothing() {
    for db in dbs("own_rf_noop").await {
        for joinable in [true, false] {
            let options = TxOptions::new().joinable(joinable);
            let tx = db.begin_with(options).await.unwrap();
            let line = Line::new().set(Line::title, "a").create().on(&tx).await;
            let line = line.unwrap();
            let log = statements(&db);
            let line = line.change().set(Line::title, "a").update().on(&tx).await;
            let line = line.unwrap();
            assert_eq!(log.all(), [""; 0]);
            let renamed = line.change().set(Line::title, "b").update();
            renamed.on(&tx).await.unwrap();
            let sent = log.all();
            let words: Vec<_> = sent.iter().filter_map(|s| s.split(' ').next()).collect();
            if joinable {
                assert_eq!(words, ["UPDATE"]);
            } else {
                assert_eq!(words, ["SAVEPOINT", "UPDATE", "RELEASE"]);
            }
            tx.commit().await.unwrap();
        }
        assert_eq!(count(&db, "rows_of WHERE title = 'b'").await, 2);
        db.close().await;
    }
}

/// Start a transaction and drop it as soon as it waits, which is in its `BEGIN` most of the time.
async fn give_up_beginning(db: &Db) {
    for _ in 0..50 {
        let mut block = Box::pin(db.transaction::<_, (), Error>(async |tx| {
            run_in(tx).await;
            std::future::pending().await
        }));
        std::future::poll_fn(|context| {
            std::task::Poll::Ready(block.as_mut().poll(context).is_ready())
        })
        .await;
        drop(block);
    }
}

async fn run_in(tx: &loco_orm::Transaction<'_>) {
    raw::execute("INSERT INTO kept (id) VALUES (2)")
        .run()
        .on(tx)
        .await
        .ok();
}

/// A task dropped in its `BEGIN` takes the connection of a database file with it. The one of a memory database stays:
/// it is the database.
#[tokio::test]
async fn a_dropped_begin_never_loses_a_database() {
    let file = File::new("own_rf_begin");
    for url in ["sqlite::memory:".to_owned(), file.url()] {
        let db = Db::connect_with(ConnectOptions::new(&url).max_connections(1))
            .await
            .unwrap();
        run(&db, "CREATE TABLE kept (id BIGINT)").await;
        run(&db, "INSERT INTO kept VALUES (1)").await;
        let _ = db.raw_connection();
        give_up_beginning(&db).await;
        assert_eq!(count(&db, "kept").await, 1, "{url}");
        let tx = db.begin().await.unwrap();
        run_in(&tx).await;
        tx.commit().await.unwrap();
        assert_eq!(count(&db, "kept").await, 2, "{url}");
        db.close().await;
    }
}

/// PostgreSQL 18 answers a delete that `ON DELETE RESTRICT` stops with a code of its own.
#[tokio::test]
async fn a_restricted_delete_is_a_foreign_key_violation() {
    for db in dbs("own_rf_restrict").await {
        if db.dialect() != Dialect::Postgres {
            continue;
        }
        for code in ["23001", "23503"] {
            let sql =
                format!("DO $$ BEGIN RAISE EXCEPTION 'stopped' USING ERRCODE = '{code}'; END $$");
            let error = raw::execute(&sql).run().on(&db).await.unwrap_err();
            let is = matches!(error.as_db_error(), Some(Error::ForeignKeyViolation(_)));
            assert!(is, "{code}: {error:?}");
        }
        db.close().await;
    }
}
