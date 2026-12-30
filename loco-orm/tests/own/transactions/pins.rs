//! Pinned handles ([`Db::pinned`]): a test's session on one connection, and the console's protected one.
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use loco_orm::exec::{Deferred, TxStep};
use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Db, Dialect, Error, Primary, Protection, TxOptions};

use super::connections::Line;
use super::handles::Entry;
use super::{count, dbs, run, statements, File};

async fn insert(on: &impl Primary) {
    let sql = "INSERT INTO rows_of (title) VALUES ('x')";
    raw::execute(sql).run().on(on).await.unwrap();
}

/// What was asked to run when the pin ends runs once: at `unpin`, or when the last handle drops.
#[tokio::test]
async fn the_end_of_a_pin_is_announced_once() {
    for db in dbs("own_tx_pin_end").await {
        for unpin in [true, false] {
            let ends = Arc::new(AtomicUsize::new(0));
            let pinned = db.pinned().await.unwrap();
            let clone = pinned.clone();
            let seen = Arc::clone(&ends);
            assert!(pinned.__at_end(move || {
                seen.fetch_add(1, Ordering::Relaxed);
            }));
            insert(&pinned).await;
            drop(clone);
            assert_eq!(ends.load(Ordering::Relaxed), 0);
            if unpin {
                assert!(pinned.unpin().await.unwrap(), "this call ended it");
                assert_eq!(ends.load(Ordering::Relaxed), 1);
                let after = raw::execute("SELECT 1").run().on(&pinned).await;
                assert!(after.is_err(), "the handle does not go to the pool");
            }
            drop(pinned);
            assert_eq!(ends.load(Ordering::Relaxed), 1);
            assert_eq!(count(&db, "rows_of").await, 0, "nothing was kept");
        }
        db.close().await;
    }
}

/// A protected session dropped without `unpin` gives an in-memory database back to its other handles.
#[tokio::test]
async fn a_dropped_protected_session_frees_the_database() {
    let db = dbs("own_tx_pin_drop").await.swap_remove(0);
    let session = db.pinned_protected(Protection::Sandbox).await.unwrap();
    insert(&session).await;
    let refused = db.acquire().await.err().unwrap();
    assert!(matches!(refused, Error::Refused(_)), "{refused}");
    drop(session);
    assert_eq!(count(&db, "rows_of").await, 0);
    insert(&db).await;
    assert_eq!(count(&db, "rows_of").await, 1);
}

/// Two transactions of one task: ending the outer one first keeps the inner one whole.
#[tokio::test]
async fn an_outer_transaction_may_end_before_an_inner_one() {
    for db in dbs("own_tx_pin_order").await {
        for keep in [true, false] {
            let pinned = db.pinned().await.unwrap();
            let outer = pinned.begin().await.unwrap();
            insert(&outer).await;
            let inner = pinned.begin().await.unwrap();
            insert(&inner).await;
            outer.commit().await.unwrap();
            insert(&inner).await;
            if keep {
                inner.commit().await.unwrap();
            } else {
                inner.rollback().await.unwrap();
            }
            let left = if keep { 3 } else { 1 };
            assert_eq!(count(&pinned, "rows_of").await, left);
            assert!(pinned.unpin().await.unwrap());
        }
        db.close().await;
    }
}

/// A block on a pinned handle is a savepoint of its own name, and an empty one sends nothing.
#[tokio::test]
async fn a_block_on_a_pin_is_a_savepoint() {
    for db in dbs("own_tx_pin_block").await {
        let pinned = db.pinned().await.unwrap();
        insert(&pinned).await;
        let sent = statements(&db);
        pinned
            .transaction::<_, _, Error>(async |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(sent.all(), [""; 0]);
        let failed: Result<(), Error> = pinned
            .transaction(async |tx| {
                insert(tx).await;
                Err(Error::RolledBack)
            })
            .await;
        assert!(failed.is_err());
        assert_eq!(sent.count("BEGIN"), 0);
        assert_eq!(sent.count("SAVEPOINT "), 1);
        assert_eq!(sent.count("ROLLBACK TO SAVEPOINT "), 1);
        assert_eq!(count(&pinned, "rows_of").await, 1);
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// `Db::savepoint` needs a pinned handle.
#[tokio::test]
async fn a_named_savepoint_needs_a_pinned_handle() {
    for db in dbs("own_tx_pin_named").await {
        let refused = db.savepoint("spot").await.err().unwrap();
        assert!(matches!(refused, Error::Configuration(_)), "{refused}");
        let pinned = db.pinned().await.unwrap();
        let spot = pinned.savepoint("spot").await.unwrap();
        insert(&pinned).await;
        spot.rollback_to().await.unwrap();
        spot.release().await.unwrap();
        assert_eq!(count(&pinned, "rows_of").await, 0);
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// A name that is a keyword is still a name.
#[tokio::test]
async fn a_savepoint_may_be_named_by_a_keyword() {
    for db in dbs("own_tx_pin_keyword").await {
        for name in ["order", "user", "select", "TO", "savepoint"] {
            let tx = db.begin().await.unwrap();
            let kept = tx.savepoint(name).await.unwrap();
            raw::execute("INSERT INTO rows_of (title) VALUES ('a')")
                .run()
                .on(&kept)
                .await
                .unwrap();
            kept.release().await.unwrap();
            let undone = tx.savepoint(name).await.unwrap();
            raw::execute("DELETE FROM rows_of")
                .run()
                .on(&undone)
                .await
                .unwrap();
            undone.rollback_to().await.unwrap();
            undone.release().await.unwrap();
            drop(tx.savepoint(name).await.unwrap());
            let rows = raw::query::<(i64,)>("SELECT count(*) FROM rows_of");
            assert_eq!(rows.one().on(&tx).await.unwrap(), (1,), "{name}");
            tx.rollback().await.unwrap();
        }
        db.close().await;
    }
}

/// Only a protected session refuses anything, and its database refuses what the guard lets pass.
#[tokio::test]
async fn a_read_only_session_cannot_write() {
    let dir = std::env::temp_dir().join(format!("loco-own-pins-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let url = format!("sqlite://{}?mode=rwc", dir.join("a.db").display());
    let file = Db::connect(&url).await.unwrap();
    run(
        &file,
        "CREATE TABLE rows_of (id INTEGER PRIMARY KEY, title TEXT)",
    )
    .await;
    let mut all = dbs("own_tx_pin_read").await;
    all.push(file);
    for db in all {
        insert(&db).await;
        let plain = db.pinned().await.unwrap();
        insert(&plain).await;
        assert_eq!(plain.take_refusals(), [""; 0]);
        plain.unpin().await.unwrap();

        let session = db.pinned_protected(Protection::ReadOnly).await.unwrap();
        assert_eq!(count(&session, "rows_of").await, 1);
        assert_eq!(session.take_refusals(), [""; 0]);
        let delete = "WITH a AS (SELECT 1) DELETE FROM rows_of";
        assert!(raw::execute(delete).run().on(&session).await.is_err());
        assert_eq!(session.take_refusals().len(), 1);
        session.unpin().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 1);
        db.close().await;
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// PostgreSQL enforces a read-only transaction on a pin too; SQLite has none.
#[tokio::test]
async fn a_read_only_transaction_on_a_pin_cannot_write() {
    for db in dbs("own_tx_pin_read_only").await.into_iter().skip(1) {
        let pinned = db.pinned().await.unwrap();
        let read_only = TxOptions::new().read_only();
        let written = pinned
            .transaction_with(read_only, async |tx| {
                raw::execute("INSERT INTO rows_of (title) VALUES ('x')")
                    .run()
                    .on(tx)
                    .await
            })
            .await;
        assert!(
            matches!(written, Err(Error::ReadOnly { .. })),
            "{written:?}"
        );
        insert(&pinned).await;
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// An inner transaction whose commit fails takes its own rows with it, not those of the pin.
#[tokio::test]
async fn a_failed_inner_commit_leaves_the_pin_as_it_was() {
    for db in dbs("own_tx_pin_fail").await {
        let pinned = db.pinned().await.unwrap();
        insert(&pinned).await;
        let inner = pinned.begin().await.unwrap();
        insert(&inner).await;
        pinned.fail_next_tx(TxStep::Commit, "commit failed");
        let failed = inner.commit().await.unwrap_err();
        assert!(failed.to_string().contains("commit failed"), "{failed}");
        assert_eq!(count(&pinned, "rows_of").await, 1);
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// A sandbox takes writes, on a file and a server too, and keeps none.
#[tokio::test]
async fn a_sandbox_can_write() {
    let file = File::new("sandbox");
    let on_file = Db::connect(&file.url()).await.unwrap();
    run(
        &on_file,
        "CREATE TABLE rows_of (id INTEGER PRIMARY KEY, title TEXT)",
    )
    .await;
    let mut all = dbs("own_tx_pin_sandbox").await;
    all.push(on_file);
    for db in all {
        let sandbox = db.pinned_protected(Protection::Sandbox).await.unwrap();
        insert(&sandbox).await;
        assert_eq!(count(&sandbox, "rows_of").await, 1);
        let again = sandbox.pinned_protected(Protection::Sandbox).await;
        assert!(matches!(again, Err(Error::Configuration(_))));
        sandbox.unpin().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 0);
        db.close().await;
    }
}

/// An ended handle can be pinned again.
#[tokio::test]
async fn an_ended_pin_can_be_pinned_again() {
    for db in dbs("own_tx_pin_again").await {
        let first = db.pinned().await.unwrap();
        first.unpin().await.unwrap();
        let second = first.pinned().await.unwrap();
        insert(&second).await;
        assert_eq!(count(&second, "rows_of").await, 1);
        second.unpin().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 0);
        db.close().await;
    }
}

/// Only a write of the ORM gets a savepoint on a pin: not a read, not a statement the caller wrote.
#[tokio::test]
async fn a_read_on_a_pin_gets_no_savepoint() {
    for db in dbs("own_tx_pin_reads").await {
        let pinned = db.pinned().await.unwrap();
        insert(&pinned).await;
        let failing = "INSERT INTO rows_of (id) SELECT id FROM rows_of RETURNING id";
        let refused = raw::query::<(i64,)>(failing).all().on(&pinned).await;
        assert!(refused.is_err());
        let after = Line::query().count().on(&pinned).await;
        // PostgreSQL ends the transaction of a statement that failed outside a savepoint.
        assert_eq!(after.is_err(), db.dialect() == Dialect::Postgres);
        pinned.unpin().await.ok();
        db.close().await;
    }
}

/// The connection a failed rollback is reported on is that of the pin, here once the first of the pool
/// and once the second.
#[tokio::test]
async fn a_failed_rollback_names_the_connection_of_the_pin() {
    let mut slots = Vec::new();
    for busy in [false, true] {
        let file = File::new("slots");
        let options = ConnectOptions::new(file.url()).max_connections(2);
        let db = Db::connect_with(options).await.unwrap();
        run(&db, "CREATE TABLE rows_of (title TEXT)").await;
        let reader = if busy {
            let reader = db.begin_with(TxOptions::new().deferred()).await;
            Some(reader.unwrap())
        } else {
            None
        };
        let pinned = db.pinned().await.unwrap();
        let inner = pinned.begin().await.unwrap();
        insert(&inner).await;
        pinned.fail_next_tx(TxStep::Rollback, "refused");
        inner.rollback().await.unwrap_err();
        slots.push(pinned.tx_fault_fired(TxStep::Rollback).await);
        drop(reader);
    }
    assert_ne!(slots[0], slots[1]);
}

/// A pinned handle has one connection: asking for another is refused at once, instead of waiting for ever.
#[tokio::test]
async fn a_pinned_handle_lends_no_connection() {
    for db in dbs("own_tx_pin_lend").await {
        let pinned = db.pinned().await.unwrap();
        let refused = pinned.acquire().await.err().unwrap();
        assert!(matches!(refused, Error::Configuration(_)), "{refused}");
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// An outer transaction rolled back takes the inner one with it: what the inner one does next is an error, and
/// dropping it leaves the pin usable.
#[tokio::test]
async fn an_outer_rollback_takes_the_inner_transaction_with_it() {
    for db in dbs("own_tx_pin_outer").await {
        for ask in [true, false] {
            let pinned = db.pinned().await.unwrap();
            insert(&pinned).await;
            let outer = pinned.begin().await.unwrap();
            insert(&outer).await;
            let inner = pinned.begin().await.unwrap();
            insert(&inner).await;
            outer.rollback().await.unwrap();
            if ask {
                let gone = raw::execute("SELECT 1").run().on(&inner).await;
                let gone = gone.unwrap_err().to_string();
                assert!(gone.contains("has rolled back"), "{gone}");
                inner.commit().await.unwrap_err();
            } else {
                drop(inner);
            }
            assert_eq!(count(&pinned, "rows_of").await, 1);
            insert(&pinned).await;
            assert_eq!(count(&pinned, "rows_of").await, 2);
            pinned.unpin().await.unwrap();
        }
        db.close().await;
    }
}

/// A transaction dropped on a pin is rolled back, and nothing else is.
#[tokio::test]
async fn a_dropped_transaction_on_a_pin_is_undone() {
    for db in dbs("own_tx_pin_dropped").await {
        let pinned = db.pinned().await.unwrap();
        insert(&pinned).await;
        let inner = pinned.begin().await.unwrap();
        insert(&inner).await;
        drop(inner);
        assert_eq!(count(&pinned, "rows_of").await, 1);
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// A savepoint inside a transaction on a pin takes back its own rows only.
#[tokio::test]
async fn a_savepoint_in_a_transaction_on_a_pin_takes_back_its_own() {
    for db in dbs("own_tx_pin_spot").await {
        let pinned = db.pinned().await.unwrap();
        let tx = pinned.begin().await.unwrap();
        insert(&tx).await;
        let spot = tx.savepoint("spot").await.unwrap();
        insert(&spot).await;
        spot.rollback().await.unwrap();
        assert_eq!(count(&pinned, "rows_of").await, 1);
        tx.commit().await.unwrap();
        assert_eq!(count(&pinned, "rows_of").await, 1);
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// A write of the ORM that fails on a pin takes nothing with it, and the pin goes on; one that works leaves no
/// savepoint behind.
#[tokio::test]
async fn a_failed_write_leaves_the_pin_usable() {
    for db in dbs("own_tx_pin_write").await {
        run(&db, "CREATE UNIQUE INDEX one_title ON rows_of (title)").await;
        let pinned = db.pinned().await.unwrap();
        let sent = statements(&db);
        for title in ["a", "b"] {
            Entry::new()
                .set(Entry::title, title)
                .create()
                .on(&pinned)
                .await
                .unwrap();
        }
        assert_eq!(sent.count("SAVEPOINT "), 2);
        assert_eq!(sent.count("RELEASE SAVEPOINT "), 2);
        let taken = Entry::new().set(Entry::title, "a").create().on(&pinned);
        assert!(matches!(taken.await, Err(Error::UniqueViolation { .. })));
        let all = Entry::query()
            .filter(Entry::title.ne("z"))
            .change()
            .set(Entry::title, "c")
            .update_all();
        let all = all.on(&pinned).await;
        assert!(matches!(all, Err(Error::UniqueViolation { .. })), "{all:?}");
        assert_eq!(sent.count("ROLLBACK TO SAVEPOINT "), 2, "{:?}", sent.all());
        assert_eq!(count(&pinned, "rows_of").await, 2);
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// A job queued in a transaction on a pin gets a handle on the pin: it sees the rows, and is undone with them.
#[tokio::test]
async fn a_job_of_a_pin_writes_on_the_pin() {
    for db in dbs("own_tx_pin_job").await {
        let pinned = db.pinned().await.unwrap();
        let tx = pinned.begin().await.unwrap();
        insert(&tx).await;
        tx.__defer(Deferred::enqueue(|_op, db| {
            Box::pin(async move {
                assert_eq!(count(db, "rows_of").await, 1);
                insert(db).await;
                Ok(())
            })
        }))
        .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(count(&pinned, "rows_of").await, 2);
        pinned.unpin().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 0);
        db.close().await;
    }
}

/// A protected session of a file or a server has a connection of its own; the database goes on without it.
#[tokio::test]
async fn a_protected_session_has_its_own_connection() {
    let file = File::new("own-session");
    let options = ConnectOptions::new(file.url())
        .pragma("cache_size", "-4321")
        .max_connections(1);
    let db = Db::connect_with(options).await.unwrap();
    run(
        &db,
        "CREATE TABLE rows_of (id INTEGER PRIMARY KEY, title TEXT)",
    )
    .await;
    let mut all: Vec<Db> = dbs("own_tx_pin_apart").await.into_iter().skip(1).collect();
    all.push(db);
    for db in all {
        for protection in [Protection::Sandbox, Protection::ReadOnly] {
            let session = db.pinned_protected(protection).await.unwrap();
            assert_eq!(session.protection(), Some(protection));
            assert_eq!(session.protection_lost(), None);
            assert_eq!(db.protection(), None);
            assert_eq!(count(&session, "rows_of").await, 0);
            if db.dialect() == Dialect::Sqlite {
                let size: (i64,) = raw::query("PRAGMA cache_size")
                    .one()
                    .on(&session)
                    .await
                    .unwrap();
                assert_eq!(size.0, -4321, "it is set up as the others are");
            }
            drop(db.acquire().await.unwrap());
            session.unpin().await.unwrap();
        }
        db.close().await;
    }
}

/// A sandbox over a database opened read-only cannot write either.
#[tokio::test]
async fn a_sandbox_of_a_read_only_database_cannot_write() {
    let file = File::new("read-only");
    let db = Db::connect(&file.url()).await.unwrap();
    run(
        &db,
        "CREATE TABLE rows_of (id INTEGER PRIMARY KEY, title TEXT)",
    )
    .await;
    let options = ConnectOptions::new(file.url()).read_only(true);
    let reader = Db::connect_with(options).await.unwrap();
    let refused = match reader.pinned_protected(Protection::Sandbox).await {
        Ok(session) => raw::execute("DELETE FROM rows_of").run().on(&session).await,
        Err(error) => Err(error),
    };
    let refused = refused.unwrap_err().to_string();
    assert!(refused.contains("readonly database"), "{refused}");
}

/// PostgreSQL: a protected session whose connection is cut says so, and runs nothing more.
#[tokio::test]
async fn a_protected_session_says_when_it_is_lost() {
    for db in dbs("own_tx_pin_lost").await.into_iter().skip(1) {
        let session = db.pinned_protected(Protection::Sandbox).await.unwrap();
        let (pid,): (i32,) = raw::query("SELECT pg_backend_pid()")
            .one()
            .on(&session)
            .await
            .unwrap();
        run(&db, &format!("SELECT pg_terminate_backend({pid})")).await;
        let select = || raw::execute("SELECT 1").run();
        select().on(&session).await.unwrap_err();
        let lost = session.protection_lost().unwrap();
        assert!(lost.contains("nothing more is run"), "{lost}");
        let refused = select().on(&session).await;
        assert!(matches!(refused, Err(Error::Refused(_))), "{refused:?}");
        db.close().await;
    }
}

/// A pin can be ended where nothing can be awaited (a test that panicked): its rows are gone, its connection is
/// free, and its handles refuse.
#[tokio::test]
async fn a_pin_can_be_ended_without_waiting() {
    for db in dbs("own_tx_pin_now").await {
        let pinned = db.pinned().await.unwrap();
        insert(&pinned).await;
        pinned.__end_pin();
        let ended = raw::execute("SELECT 1").run().on(&pinned).await;
        let ended = ended.unwrap_err().to_string();
        assert!(ended.contains("has ended"), "{ended}");
        assert!(!pinned.unpin().await.unwrap_or(false));
        if db.dialect() == Dialect::Postgres {
            assert_eq!(count(&db, "rows_of").await, 0);
        }
        db.close().await;
    }
}

/// A write given up after any number of polls, also while it waits for the connection, leaves the
/// next statement working.
#[tokio::test]
async fn a_write_given_up_at_any_poll_leaves_the_pin_usable() {
    for db in dbs("own_tx_pin_cut").await {
        let pinned = db.pinned().await.unwrap();
        for round in 0..300 {
            let write = async {
                Entry::new()
                    .set(Entry::title, "cut")
                    .create()
                    .on(&pinned)
                    .await
            };
            let mut write = Box::pin(write);
            for _ in 0..=round % 7 {
                let polled = std::future::poll_fn(|cx| {
                    std::task::Poll::Ready(write.as_mut().poll(cx).is_ready())
                });
                if polled.await {
                    break;
                }
                if round % 2 == 0 {
                    tokio::task::yield_now().await;
                }
            }
            drop(write);
            let after = raw::execute("SELECT 1").run().on(&pinned).await;
            assert!(after.is_ok(), "round {round}: {after:?}");
        }
        pinned.unpin().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 0);
    }
}

/// Two rows with one key: the second is refused, and PostgreSQL takes nothing more in that transaction.
async fn break_it(on: &impl Primary) {
    let sql = "INSERT INTO rows_of (id, title) VALUES (100, 'x')";
    raw::execute(sql).run().on(on).await.unwrap();
    let again = raw::execute(sql).run().on(on).await;
    assert!(matches!(again, Err(Error::UniqueViolation { .. })));
}

/// PostgreSQL refuses to release the savepoint of a transaction in which a statement failed. The commit says so
/// and takes that transaction back, however deep it is; those around it and the pin go on.
#[tokio::test]
async fn a_commit_the_server_refuses_leaves_what_is_around_it_usable() {
    for db in dbs("own_tx_pin_broken").await {
        for depth in 1..=3 {
            let pinned = db.pinned().await.unwrap();
            let mut around = Vec::new();
            for _ in 1..depth {
                let tx = pinned.begin().await.unwrap();
                insert(&tx).await;
                around.push(tx);
            }
            let broken = pinned.begin().await.unwrap();
            break_it(&broken).await;
            let committed = broken.commit().await;
            let postgres = db.dialect() == Dialect::Postgres;
            assert_eq!(committed.is_err(), postgres, "{committed:?}");
            // SQLite undoes the statement alone, so the first row of the two is kept.
            let mut rows = i64::from(!postgres) + depth - 1;
            assert_eq!(count(&pinned, "rows_of").await, rows);
            while let Some(tx) = around.pop() {
                insert(&tx).await;
                rows += 1;
                tx.commit().await.unwrap();
                assert_eq!(count(&pinned, "rows_of").await, rows);
            }
            insert(&pinned).await;
            assert_eq!(count(&pinned, "rows_of").await, rows + 1);
            pinned.unpin().await.unwrap();
        }
        db.close().await;
    }
}

/// A transaction in which a statement failed, dropped or rolled back in place of committed.
#[tokio::test]
async fn a_broken_transaction_on_a_pin_can_be_dropped_or_rolled_back() {
    for db in dbs("own_tx_pin_let_go").await {
        for dropped in [true, false] {
            let pinned = db.pinned().await.unwrap();
            let outer = pinned.begin().await.unwrap();
            insert(&outer).await;
            let broken = pinned.begin().await.unwrap();
            break_it(&broken).await;
            if dropped {
                drop(broken);
            } else {
                broken.rollback().await.unwrap();
            }
            insert(&outer).await;
            outer.commit().await.unwrap();
            assert_eq!(count(&pinned, "rows_of").await, 2);
            pinned.unpin().await.unwrap();
        }
        db.close().await;
    }
}

/// PostgreSQL refuses the savepoint of a transaction, a block or a write inside a broken transaction. There is
/// nothing to go back to, so the broken one can be rolled back and the pin goes on.
#[tokio::test]
async fn a_savepoint_the_server_refused_is_not_gone_back_to() {
    for db in dbs("own_tx_pin_refused").await.into_iter().skip(1) {
        let pinned = db.pinned().await.unwrap();
        for inner in ["begin", "block", "write"] {
            let outer = pinned.begin().await.unwrap();
            break_it(&outer).await;
            let refused = match inner {
                "begin" => pinned.begin().await.map(drop),
                "block" => {
                    let read = raw::execute("SELECT 1").run();
                    let block = pinned.transaction(async |tx| read.on(tx).await);
                    block.await.map(drop)
                }
                _ => {
                    let write = Entry::new().set(Entry::title, "x").create();
                    write.on(&pinned).await.map(drop)
                }
            };
            assert!(
                matches!(refused, Err(Error::TransactionAborted)),
                "{inner}: {refused:?}"
            );
            outer.rollback().await.unwrap();
            assert_eq!(count(&pinned, "rows_of").await, 0, "{inner}");
        }
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// A protected session opens the one connection it runs on, however many the database keeps ready.
#[tokio::test]
async fn a_protected_session_is_one_connection() {
    let file = File::new("own_tx_pin_one");
    let options = ConnectOptions::new(file.url())
        .min_connections(3)
        .max_connections(5);
    let db = Db::connect_with(options).await.unwrap();
    assert_eq!(db.pool_status().size, 3);
    let session = db.pinned_protected(Protection::Sandbox).await.unwrap();
    assert_eq!(session.pool_status().size, 1);
}
