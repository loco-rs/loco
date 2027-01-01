//! What a handle says of the transaction it is in, what runs when there is none, and which database a
//! statement that names none goes to.
use std::time::Duration;

use loco_orm::exec::{Current, Deferred, Executor};
use loco_orm::prelude::*;
use loco_orm::{
    raw, Base, ConnectOptions, Db, Error, Protection, Registry, Role, Scope, ShardKey,
    TransactionEvent, TransactionOutcome, TxOptions,
};

use super::blocks::{Note, Post};
use super::connections::Line;
use super::{common, count, dbs, run, statements, targets, Dialect, File, Log};

/// Callbacks of an update that say in `log` what ran.
fn told(log: &Log) -> Deferred {
    let (kept, undone) = (log.clone(), log.clone());
    Deferred::new(
        Op::Update,
        move |_| {
            kept.push("committed");
            Ok(())
        },
        move |_| {
            undone.push("rolled back");
            Ok(())
        },
    )
}

/// A database on several connections for each kind: a file for SQLite, whose memory database has one.
async fn wide(name: &str, connections: u32) -> (File, Vec<Db>) {
    let file = File::new(name);
    let mut all = vec![ConnectOptions::new(file.url())];
    all.extend(targets(name).await.into_iter().skip(1));
    let mut out = Vec::new();
    for options in all {
        let db = Db::connect_with(options.max_connections(connections))
            .await
            .unwrap();
        run(&db, "CREATE TABLE rows_of (id BIGINT, title TEXT)").await;
        out.push(db);
    }
    (file, out)
}

fn no_transaction(on: &impl Executor) {
    assert!(!on.__in_transaction());
    assert!(!on.__in_block());
    assert!(on.__deleting().is_none());
    assert!(on.__destroyed().is_none());
    assert_eq!(on.__take_later("rows_of:1", false), None);
}

/// Outside a transaction no handle is in a block, and none keeps rows or touches for a commit.
#[tokio::test]
async fn a_handle_outside_a_transaction_holds_nothing_for_a_commit() {
    for db in dbs("own_st_none").await {
        let registry = Registry::new().connect(Base::ROOT, ShardKey::DEFAULT, db.clone());
        no_transaction(&db);
        no_transaction(&registry.route(Base::ROOT, &Scope::new()).unwrap());
        no_transaction(&db.acquire().await.unwrap());
        let tx = db.begin().await.unwrap();
        assert!(tx.__in_block() && tx.__deleting().is_some() && tx.__destroyed().is_some());
        tx.rollback().await.unwrap();
        db.close().await;
    }
}

/// On a held connection with no transaction a commit callback runs at once.
#[tokio::test]
async fn a_held_connection_has_no_commit_to_wait_for() {
    for db in dbs("own_st_held").await {
        let log = Log::default();
        let connection = db.acquire().await.unwrap();
        connection.__defer(told(&log)).unwrap();
        assert_eq!(log.all(), ["committed"]);
        drop(connection);
        db.close().await;
    }
}

/// `before_commit` comes before `after_commit` also where nobody waits for the transaction's own commit.
#[tokio::test]
async fn before_commit_runs_in_an_unjoinable_transaction() {
    for db in dbs("own_st_before").await {
        let log = Log::default();
        let both = || {
            let before = log.clone();
            told(&log).before(move |_| {
                before.push("before");
                Ok(())
            })
        };
        let options = TxOptions::new().joinable(false);
        let tx = db.begin_with(options).await.unwrap();
        tx.__defer(both()).unwrap();
        assert_eq!(log.all(), ["before", "committed"]);
        let block = tx.begin_savepoint().await.unwrap();
        block.__defer(both()).unwrap();
        assert_eq!(log.all().len(), 2, "sent while the block is open");
        block.commit().await.unwrap();
        assert_eq!(log.all()[2..], ["before", "committed"]);
        tx.rollback().await.unwrap();
        assert_eq!(log.all().len(), 4);
        db.close().await;
    }
}

/// What a sandbox writes is never committed: it runs no commit callback.
#[tokio::test]
async fn a_sandbox_runs_no_commit_callback() {
    for db in dbs("own_st_sandbox").await {
        let log = Log::default();
        let sandbox = db.pinned_protected(Protection::Sandbox).await.unwrap();
        sandbox.__defer(told(&log)).unwrap();
        assert_eq!(log.all(), [""; 0]);
        db.__defer(told(&log)).unwrap();
        assert_eq!(log.all(), ["committed"]);
        drop(sandbox);
        db.close().await;
    }
}

/// Only a transaction that is opened again ends as a restart.
#[tokio::test]
async fn a_plain_reconnect_restarts_no_transaction() {
    for db in dbs("own_st_reconnect").await {
        let events = Log::default();
        let to = events.clone();
        db.on_transaction(move |event| {
            to.push(match event {
                TransactionEvent::Started { .. } => "start",
                TransactionEvent::Finished {
                    outcome: TransactionOutcome::Restart,
                    ..
                } => "restart",
                TransactionEvent::Finished { .. } => "end",
            });
        });
        let connection = db.acquire().await.unwrap();
        let begin = async || {
            connection.begin_transaction();
            let one = raw::execute("SELECT 1").run();
            one.on(&connection).await.unwrap();
        };
        begin().await;
        connection.reconnect().await.unwrap();
        assert!(!connection.transaction_open());
        assert_eq!(events.count("restart"), 0);
        begin().await;
        connection.reconnect_restoring_transactions().await.unwrap();
        assert_eq!(events.count("restart"), 1);
        connection.begin_transaction();
        connection.rollback_transaction().await.ok();
        drop(connection);
        db.close().await;
    }
}

/// A statement PostgreSQL refuses because its table changed is no longer listed as prepared.
#[tokio::test]
async fn a_stale_statement_is_no_longer_listed() {
    const READ: &str = "SELECT * FROM rows_of";
    for options in targets("own_st_stale").await.into_iter().skip(1) {
        let admin = Db::connect_with(options.clone()).await.unwrap();
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        run(&db, "CREATE TABLE rows_of (title TEXT)").await;
        let listed = || db.prepared_statements().iter().any(|s| s.contains(READ));
        let read = async || {
            db.transaction::<_, _, Error>(async |tx| {
                let rows = raw::query::<(Option<String>,)>(READ);
                rows.all().on(tx).await
            })
            .await
        };
        read().await.unwrap();
        assert!(listed());
        let wider = "ALTER TABLE rows_of ALTER COLUMN title TYPE varchar(40)";
        run(&admin, wider).await;
        read().await.unwrap_err();
        assert!(!listed());
        db.close().await;
        admin.close().await;
    }
}

/// A temporary table a transaction made hides the real one for every later read on its connection.
#[tokio::test]
async fn a_temporary_table_made_in_a_transaction_is_read_after_it() {
    let (_file, all) = wide("own_st_temp", 1).await;
    for db in all {
        run(&db, "INSERT INTO rows_of VALUES (1, 'real')").await;
        for _ in 0..3 {
            assert_eq!(count(&db, "rows_of").await, 1);
        }
        db.transaction::<_, _, Error>(async |tx| {
            for sql in [
                "CREATE TEMP TABLE rows_of (id BIGINT, title TEXT)",
                "INSERT INTO rows_of VALUES (1, 'temporary'), (2, 'temporary')",
            ] {
                raw::execute(sql).run().on(tx).await?;
            }
            Ok(())
        })
        .await
        .unwrap();
        for _ in 0..3 {
            assert_eq!(count(&db, "rows_of").await, 2);
        }
        let read = raw::query::<(i64, String)>("SELECT id, title FROM rows_of ORDER BY id");
        let titles = read.all().on(&db).await.unwrap();
        assert!(titles.iter().all(|(_, title)| title == "temporary"));
        db.close().await;
    }
}

/// SQLite has one writer: transactions that find it taken write in the order they asked.
#[tokio::test]
async fn deferred_transactions_write_in_the_order_they_asked() {
    let (_file, mut all) = wide("own_st_turns", 10).await;
    let db = all.remove(0);
    let log = Log::default();
    let deferred = || TxOptions::new().deferred();
    let write = async |tx: &loco_orm::Transaction<'_>, id: u32| {
        let sql = format!("INSERT INTO rows_of VALUES ({id}, 'x')");
        raw::execute(&sql).run().on(tx).await.unwrap();
    };
    let first = db.begin_with(deferred()).await.unwrap();
    write(&first, 0).await;
    let sent = statements(&db);
    let mut waiting = tokio::task::JoinSet::new();
    for id in 1_u32..9 {
        let (db, log) = (db.clone(), log.clone());
        waiting.spawn(async move {
            let tx = db.begin_with(deferred()).await.unwrap();
            write(&tx, id).await;
            log.push(id.to_string());
            tx.commit().await.unwrap();
        });
        // Its transaction is open once its write is all it waits for.
        while sent.count("BEGIN") < id as usize {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(log.all(), [""; 0]);
    first.commit().await.unwrap();
    while let Some(done) = waiting.join_next().await {
        done.unwrap();
    }
    assert_eq!(log.all(), ["1", "2", "3", "4", "5", "6", "7", "8"]);
    db.close().await;
}

/// A statement of a callback that names no database goes where the caller's go, not where the rows come from.
#[tokio::test]
async fn a_callback_writes_to_the_database_of_its_caller() {
    let from = dbs("own_st_from").await;
    let home = dbs("own_st_home").await;
    for (from, home) in from.iter().zip(&home) {
        run(from, "INSERT INTO rows_of (title) VALUES ('a'), ('b')").await;
        let copy = async |line: Line| {
            Line::new().set(Line::title, line.title).create().await?;
            Ok(())
        };
        home.scope(async { Line::query().find_each(copy).on(from).await.unwrap() })
            .await;
        assert_eq!(count(home, "rows_of").await, 2);
        assert_eq!(count(from, "rows_of").await, 2);
        from.close().await;
        home.close().await;
    }
}

/// `no_touching` holds for the statements of its scope that name no database.
#[tokio::test]
async fn a_scope_under_no_touching_leaves_the_parent() {
    for db in dbs("own_st_untouched").await {
        let (id, time) = match db.dialect() {
            Dialect::Postgres => ("BIGSERIAL PRIMARY KEY", "TIMESTAMPTZ"),
            _ => ("INTEGER PRIMARY KEY", "TEXT"),
        };
        for sql in [
            format!("CREATE TABLE own_posts (id {id}, updated_at {time} NOT NULL)"),
            format!("CREATE TABLE own_notes (id {id}, post_id BIGINT NOT NULL)"),
            "INSERT INTO own_posts (updated_at) VALUES ('2001-02-03T04:05:06Z')".to_owned(),
        ] {
            run(&db, &sql).await;
        }
        let post = async || Post::query().first().on(&db).await.unwrap().unwrap();
        let first = post().await;
        let note = || Note::new().set(Note::post_id, first.id).create();
        let quiet = db.no_touching::<Post>();
        // The database behind the guard, which a write takes its own transaction on.
        let quiet = quiet.__pool().unwrap();
        quiet.scope(async { note().await.unwrap() }).await;
        assert_eq!(post().await.updated_at, first.updated_at);
        db.scope(async { note().await.unwrap() }).await;
        assert_ne!(post().await.updated_at, first.updated_at);
        db.close().await;
    }
}

/// In a test's fixture transaction, a guard of the same database has to be named as it has outside one.
#[tokio::test]
async fn a_guard_is_named_inside_a_fixture_transaction() {
    let (_file, all) = wide("own_st_named", 3).await;
    for db in all {
        // Deferred: on SQLite both only read, side by side.
        let begin = || db.begin_with(TxOptions::new().deferred());
        let tx = begin().await.unwrap();
        tx.__fixture();
        tx.scope(async {
            Line::query().count().await.unwrap();
            let guard = begin().await.unwrap();
            let missed = Line::query().count().await;
            assert!(matches!(missed, Err(Error::Scope(_))), "{missed:?}");
            Line::query().count().on(&guard).await.unwrap();
            guard.rollback().await.unwrap();
            Line::query().count().await.unwrap();
        })
        .await;
        tx.rollback().await.unwrap();
        db.close().await;
    }
}

/// The reading role has a pool of its own only where a replica is configured.
#[tokio::test]
async fn a_replica_is_a_pool_of_its_own() {
    let file = File::new("pools");
    let mut urls = vec![file.url()];
    urls.extend(common::pg_server_url());
    for url in urls {
        let options = ConnectOptions::new(&url);
        let db = Db::connect_with(options.clone()).await.unwrap();
        assert_eq!(db.pool_id(Role::Reading), db.pool_id(Role::Writing));
        db.close().await;
        let db = Db::connect_with(options.replica_url(&url)).await.unwrap();
        assert_eq!(db.pool_id(Role::Reading), db.pool_id(Role::Writing) + 1);
        db.close().await;
    }
}

/// The database of a savepoint on a pinned handle is that handle, not the pool behind it.
#[tokio::test]
async fn a_savepoint_of_a_pin_is_on_the_pin() {
    for db in dbs("own_st_pin").await {
        let pinned = db.pinned().await.unwrap();
        let savepoint = pinned.savepoint("a").await.unwrap();
        let inside = savepoint.scope(async { Current::db() }).await.unwrap();
        assert!(inside.is_pinned());
        run(&inside, "INSERT INTO rows_of (title) VALUES ('x')").await;
        savepoint.rollback_to().await.unwrap();
        assert_eq!(count(&pinned, "rows_of").await, 0);
        drop((inside, savepoint));
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}
