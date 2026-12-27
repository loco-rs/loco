//! Pools and the connections they hand out.
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use loco_orm::error::Phase;
use loco_orm::prelude::*;
use loco_orm::{
    raw, set_strict_strings_by_default, AsyncDestroyer, ConnectOptions, Connection,
    DefaultTimezone, DestroyJob, Dialect, FixedClock, Retry, Role, TxOptions,
};

use super::{alone, common, count, dbs, run, statements, targets, File, Log};

#[model(table_name = "rows_of", callbacks)]
pub struct Line {
    pub id: Id<Line>,
    pub title: Option<String>,
}

static COMMITTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl Callbacks for Line {
    fn after_commit(&self, _op: Op) {
        if let Some(title) = self.title.as_deref().filter(|t| t.starts_with("first ")) {
            COMMITTED.lock().unwrap().push(title.to_owned());
        }
    }
}

#[model(table_name = "own_shelves")]
#[has_many(books: Book, foreign_key = shelf_id, dependent = destroy_async)]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub updated_at: Timestamp,
    pub checked_at: Option<Timestamp>,
}

#[model(table_name = "own_books")]
pub struct Book {
    pub id: Id<Book>,
    pub shelf_id: Option<Id<Shelf>>,
}

#[model(table_name = "clocks")]
pub struct Clock {
    pub id: Id<Clock>,
    pub at: Timestamp,
}

#[derive(Default)]
struct Queue(Mutex<Vec<DestroyJob>>);

impl AsyncDestroyer for Queue {
    fn enqueue(&self, job: DestroyJob) -> Result<()> {
        self.0.lock().unwrap().push(job);
        Ok(())
    }
}

async fn eventually(mut holds: impl AsyncFnMut() -> bool) -> bool {
    for _ in 0..200 {
        if holds().await {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    false
}

async fn shelves(db: &Db) {
    let (id, time) = match db.dialect() {
        Dialect::Postgres => ("BIGSERIAL PRIMARY KEY", "TIMESTAMPTZ"),
        _ => ("INTEGER PRIMARY KEY", "TEXT"),
    };
    run(
        db,
        &format!(
            "CREATE TABLE own_shelves (id {id}, updated_at {time} NOT NULL, checked_at {time})"
        ),
    )
    .await;
    run(
        db,
        &format!("CREATE TABLE own_books (id {id}, shelf_id BIGINT)"),
    )
    .await;
}

/// Rails `SQLite3Adapter.strict_strings_by_default`: `"nothing"` names no column.
#[tokio::test]
async fn strict_strings_can_be_the_default() {
    if !alone("LOCO_OWN_STRICT", "1") {
        return;
    }
    let refused = async || {
        let db = Db::connect("sqlite::memory:").await.unwrap();
        raw::execute("SELECT \"nothing\"")
            .run()
            .on(&db)
            .await
            .is_err()
    };
    assert!(!refused().await);
    set_strict_strings_by_default(true);
    assert!(refused().await);
    set_strict_strings_by_default(false);
    assert!(!refused().await);
}

/// Rails `async_enabled?` and `current_transaction.joinable?`.
#[tokio::test]
async fn an_async_calculation_is_refused_inside_a_transaction() {
    let file = File::new("async");
    let mut all = vec![
        Db::connect_with(ConnectOptions::new(file.url()).max_connections(3))
            .await
            .unwrap(),
    ];
    run(
        &all[0],
        "CREATE TABLE rows_of (id INTEGER PRIMARY KEY, title TEXT)",
    )
    .await;
    for options in targets("own_tx_async").await.into_iter().skip(1) {
        let db = Db::connect_with(options.max_connections(3)).await.unwrap();
        run(
            &db,
            "CREATE TABLE rows_of (id BIGSERIAL PRIMARY KEY, title TEXT)",
        )
        .await;
        all.push(db);
    }
    for db in all {
        for (joinable, refused) in [(true, true), (false, false)] {
            let options = TxOptions::new().joinable(joinable);
            let tx = db.begin_with(options).await.unwrap();
            assert_eq!(tx.is_joinable(), joinable);
            let out = Line::query().count_async().on(&tx).await;
            assert_eq!(
                matches!(out, Err(Error::AsynchronousQueryInsideTransaction)),
                refused
            );
            if !refused {
                assert_eq!(out.unwrap().wait().await.unwrap(), 0);
            }
            tx.rollback().await.unwrap();
        }
        db.close().await;
    }
}

/// A database name in a URL may be percent-encoded, and must be there.
#[tokio::test]
async fn a_postgres_database_is_named_by_its_url() {
    for url in [
        "postgres://a",
        "postgres://a/",
        "postgres://nowhere.invalid/",
    ] {
        for out in [
            Db::create_database(url, None).await,
            Db::drop_database(url).await,
        ] {
            let error = out.unwrap_err().to_string();
            assert!(error.contains("the URL names no database"), "{error}");
        }
    }
    let Ok(url) = common::pg_server_url() else {
        return;
    };
    let base = url.split('?').next().unwrap().rsplit_once('/').unwrap().0;
    // `%2D` is `-` and `%C3%A9` is `é`; an `%` that starts no escape is itself.
    let own = std::process::id();
    let encoded = format!("{base}/own%2Ddb%C3%A9%2D{own}");
    Db::drop_database(&encoded).await.unwrap();
    assert!(Db::create_database(&encoded, None).await.unwrap());
    let server = Db::connect(&url).await.unwrap();
    let there = format!("SELECT count(*) FROM pg_database WHERE datname = 'own-dbé-{own}'");
    assert_eq!(
        raw::query::<(i64,)>(&there)
            .one()
            .on(&server)
            .await
            .unwrap()
            .0,
        1
    );
    assert!(!Db::create_database(&encoded, None).await.unwrap());
    let user = Db::connect(&encoded).await.unwrap();
    run(&user, "SELECT 1").await;
    let in_use = Db::drop_database(&encoded).await.unwrap_err();
    assert!(matches!(in_use, Error::Database(_)), "{in_use}");
    user.close().await;
    assert!(Db::drop_database(&encoded).await.unwrap());
    assert!(!Db::drop_database(&encoded).await.unwrap());
    server.close().await;
}

#[tokio::test]
async fn dropping_a_sqlite_database_tells_missing_from_refused() {
    let file = File::new("drop");
    assert!(!Db::drop_database(&file.url()).await.unwrap(), "no file");
    std::fs::create_dir(file.0.join("a.db")).unwrap();
    let refused = Db::drop_database(&file.url()).await.unwrap_err();
    let named = file.0.join("a.db").display().to_string();
    assert!(
        matches!(&refused, Error::DatabaseFile { path, .. } if *path == named),
        "{refused}"
    );
    assert!(file.0.join("a.db").is_dir());
}

#[tokio::test]
async fn a_pool_says_how_it_was_opened() {
    let options = || ConnectOptions::new("sqlite::memory:");
    let plain = Db::connect_with(options()).await.unwrap();
    assert_eq!(plain.default_timezone(), DefaultTimezone::Utc);
    assert!(!plain.shared_cache() && !plain.advisory_locks_enabled());
    let local = Db::connect_with(options().default_timezone(DefaultTimezone::Local))
        .await
        .unwrap();
    assert_eq!(local.default_timezone(), DefaultTimezone::Local);
    for options in targets("own_tx_opened").await.into_iter().skip(1) {
        let db = Db::connect_with(options.clone()).await.unwrap();
        assert!(db.advisory_locks_enabled());
        let off = Db::connect_with(options.advisory_locks(false))
            .await
            .unwrap();
        assert!(!off.advisory_locks_enabled());
        db.close().await;
        off.close().await;
    }
}

#[tokio::test]
async fn sqlite_databases_can_share_a_cache() {
    let file = File::new("cache");
    for shared in [true, false] {
        let options = ConnectOptions::new(file.url()).shared_cache(shared);
        let db = Db::connect_with(options).await.unwrap();
        assert_eq!(db.shared_cache(), shared);
        db.close().await;
    }
}

/// Rails `default_timezone`. The zone of a process is read once, so this runs in a process of its own.
#[tokio::test]
async fn a_timestamp_is_written_in_the_zone_asked_for() {
    if !alone("TZ", "America/New_York") {
        return;
    }
    let noon = "2024-01-15T12:00:00Z".parse::<Timestamp>().unwrap();
    for options in targets("own_tx_zone").await {
        for (zone, hour) in [(DefaultTimezone::Utc, "12"), (DefaultTimezone::Local, "07")] {
            let db = Db::connect_with(options.clone().default_timezone(zone))
                .await
                .unwrap();
            let columns = match db.dialect() {
                Dialect::Postgres => "id BIGSERIAL PRIMARY KEY, at TIMESTAMPTZ",
                _ => "id INTEGER PRIMARY KEY, at TEXT",
            };
            run(&db, &format!("CREATE TEMPORARY TABLE clocks ({columns})")).await;
            Clock::new()
                .set(Clock::at, noon)
                .create()
                .on(&db)
                .await
                .unwrap();
            let text = "SELECT substr(CAST(at AS TEXT), 12, 2) FROM clocks";
            let written = raw::query::<(String,)>(text).one().on(&db).await.unwrap().0;
            assert_eq!(written, hour, "{zone:?} {:?}", db.dialect());
            assert_eq!(Clock::first().on(&db).await.unwrap().unwrap().at, noon);
            db.close().await;
        }
    }
}

/// Rails `stat[:waiting]`.
#[tokio::test]
async fn a_caller_waits_only_until_it_has_a_connection() {
    for db in dbs("own_tx_waiting").await {
        let held = db.acquire().await.unwrap();
        assert_eq!(db.pool_status().waiting, 0);
        let other = db.clone();
        let waiter = tokio::spawn(async move { drop(other.acquire().await.unwrap()) });
        assert!(eventually(async || db.pool_status().waiting == 1).await);
        drop(held);
        waiter.await.unwrap();
        assert_eq!(db.pool_status().waiting, 0);
        db.close().await;
    }
}

/// Rails `keepalive`: a dead idle connection is found by the timer, not by a statement.
#[tokio::test]
async fn an_idle_connection_that_died_is_closed() {
    for options in targets("own_tx_keepalive").await.into_iter().skip(1) {
        let admin = Db::connect_with(options.clone()).await.unwrap();
        let options = options
            .max_connections(1)
            .keepalive_interval(Some(Duration::from_millis(50)));
        let db = Db::connect_with(options).await.unwrap();
        db.ping().await.unwrap();
        assert_eq!(db.pool_status().size, 1);
        kill(&db.acquire().await.unwrap(), &admin).await;
        assert!(eventually(async || db.pool_status().size == 0).await);
        db.close().await;
        admin.close().await;
    }
}

/// End the server side of `connection`, and wait until it is gone.
pub(super) async fn kill(connection: &Connection, admin: &Db) {
    let pid = "SELECT pg_backend_pid()";
    let (pid,) = raw::query::<(i32,)>(pid)
        .one()
        .on(connection)
        .await
        .unwrap();
    let end = format!("SELECT pg_terminate_backend({pid})");
    raw::query::<(bool,)>(&end).one().on(admin).await.unwrap();
    let left = format!("SELECT count(*) FROM pg_stat_activity WHERE pid = {pid}");
    assert!(
        eventually(async || raw::query::<(i64,)>(&left).one().on(admin).await.unwrap().0 == 0)
            .await
    );
}

/// Rails `with_raw_connection`: a connection that answered is verified, one used within the
/// last two seconds is not asked again, and an older one is, and replaced when it is dead.
#[tokio::test]
async fn an_old_connection_is_checked_before_its_next_statement() {
    let select = "SELECT 1::int8";
    for options in targets("own_tx_trust").await.into_iter().skip(1) {
        let admin = Db::connect_with(options.clone()).await.unwrap();
        let db = Db::connect_with(options).await.unwrap();
        for (ago, replaced) in [(0, false), (10, true)] {
            let connection = db.acquire().await.unwrap();
            connection.verify().await.unwrap();
            assert!(connection.is_verified());
            kill(&connection, &admin).await;
            connection.clean();
            assert!(!connection.is_verified());
            connection.set_last_activity_ago(Duration::from_secs(ago));
            let out = raw::query::<(i64,)>(select).one().on(&connection).await;
            assert_eq!(out.is_ok(), replaced, "{ago}: {out:?}");
            assert_eq!(connection.is_verified(), replaced);
        }
        db.close().await;
        admin.close().await;
    }
}

#[tokio::test]
async fn a_held_connection_has_one_transaction() {
    for db in dbs("own_tx_held").await {
        let connection = db.acquire().await.unwrap();
        assert!(!connection.transaction_open());
        connection.begin_transaction();
        assert!(connection.transaction_open());
        raw::execute("INSERT INTO rows_of (title) VALUES ('x')")
            .run()
            .on(&connection)
            .await
            .unwrap();
        connection.rollback_transaction().await.unwrap();
        assert!(!connection.transaction_open());
        drop(connection);
        assert_eq!(count(&db, "rows_of").await, 0);
        db.close().await;
    }
}

/// A block on a held connection runs again, once, when the connection was lost before it wrote.
#[tokio::test]
async fn a_block_on_a_lost_connection_runs_again_once() {
    for db in dbs("own_tx_again").await {
        for (losses, writes, runs, kept) in [
            (1, false, 2, true),
            (5, false, 2, false),
            (5, true, 1, false),
        ] {
            let connection = db.acquire().await.unwrap();
            let ran = AtomicU32::new(0);
            let ran = &ran;
            let out = connection
                .transaction(async move |c| {
                    if writes {
                        let sql = "INSERT INTO rows_of (title) VALUES ('x')";
                        raw::execute(sql).run().on(c).await?;
                    }
                    if ran.fetch_add(1, Ordering::Relaxed) < losses {
                        return Err(Error::ConnectionLost {
                            phase: Phase::BeforeSend,
                        });
                    }
                    Ok(())
                })
                .await;
            assert_eq!(out.is_ok(), kept, "{out:?}");
            assert_eq!(ran.load(Ordering::Relaxed), runs);
        }
        db.close().await;
    }
}

#[tokio::test]
async fn a_lost_connection_is_retried_as_often_as_asked() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    let hour = Duration::from_secs(3600);
    for (retry, tries) in [
        (None, 1),
        (Some(Retry::times(2)), 3),
        (Some(Retry::times(2).deadline(hour)), 3),
        (Some(Retry::times(2).deadline(Duration::ZERO)), 1),
    ] {
        let ran = AtomicU32::new(0);
        let out: Result<()> = db
            .with_raw_connection(retry, || async {
                ran.fetch_add(1, Ordering::Relaxed);
                Err(Error::ConnectionLost {
                    phase: Phase::BeforeSend,
                })
            })
            .await;
        assert!(matches!(out, Err(Error::ConnectionLost { .. })));
        assert_eq!(ran.load(Ordering::Relaxed), tries, "{retry:?}");
    }
}

/// `TxOptions::retry` runs the block again after a deadlock, as often as it says.
#[tokio::test]
async fn a_deadlocked_block_runs_again_as_often_as_asked() {
    for db in dbs("own_tx_retry").await {
        for (losses, tries) in [(0, 1), (2, 3), (9, 3)] {
            let ran = AtomicU32::new(0);
            let options = TxOptions::new().retry(Retry::times(2));
            let out: Result<()> = db
                .transaction_with(options, async |tx| {
                    let sql = "INSERT INTO rows_of (title) VALUES ('x')";
                    raw::execute(sql).run().on(tx).await?;
                    if ran.fetch_add(1, Ordering::Relaxed) < losses {
                        return Err(Error::Deadlock);
                    }
                    Ok(())
                })
                .await;
            assert_eq!(out.is_ok(), losses < tries, "{out:?}");
            assert_eq!(ran.load(Ordering::Relaxed), tries);
        }
        assert_eq!(
            count(&db, "rows_of").await,
            2,
            "failed attempts left nothing"
        );
        db.close().await;
    }
}

/// Rails `run_commit_callbacks_on_first_saved_instances_in_transaction`.
#[tokio::test]
async fn commit_callbacks_run_on_the_last_or_the_first_instance() {
    for db in dbs("own_tx_first").await {
        for (first, ran) in [(false, "first b"), (true, "first a"), (false, "first b")] {
            db.set_run_commit_callbacks_on_first_saved_instances_in_transaction(first);
            COMMITTED.lock().unwrap().clear();
            let line = Line::new()
                .set(Line::title, "x")
                .create()
                .on(&db)
                .await
                .unwrap();
            db.transaction::<_, _, Error>(async |tx| {
                for title in ["first a", "first b"] {
                    let found = Line::find(line.id).on(tx).await?;
                    found
                        .change()
                        .set(Line::title, title)
                        .update()
                        .on(tx)
                        .await?;
                }
                Ok(())
            })
            .await
            .unwrap();
            assert_eq!(*COMMITTED.lock().unwrap(), [ran]);
        }
        db.close().await;
    }
}

/// `dependent = destroy_async` gives the children to the queue the pool was opened with.
#[tokio::test]
async fn a_registered_queue_gets_the_children() {
    for options in targets("own_tx_queue").await {
        let queue = Arc::new(Queue::default());
        let options = options.max_connections(1).async_destroyer(queue.clone());
        let db = Db::connect_with(options).await.unwrap();
        shelves(&db).await;
        let shelf = Shelf::new().create().on(&db).await.unwrap();
        Book::new()
            .set(Book::shelf_id, shelf.id)
            .create()
            .on(&db)
            .await
            .unwrap();
        shelf.destroy().on(&db).await.unwrap();
        assert_eq!(count(&db, "own_books").await, 1, "left to the queue");
        let jobs = std::mem::take(&mut *queue.0.lock().unwrap());
        assert_eq!(jobs.len(), 1);
        for job in jobs {
            job.run(&db).await.unwrap();
        }
        assert_eq!(count(&db, "own_books").await, 0);
        db.close().await;
    }
}

/// Rails' executor hands the request's connection back when the request ends.
#[tokio::test]
async fn a_request_gives_its_connection_back() {
    for db in dbs("own_tx_executor").await {
        let pool = db.connection_pool();
        db.with_executor(async || {
            pool.lease_connection().await?;
            assert!(pool.active_connection());
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
        assert!(!pool.active_connection());
        db.close().await;
    }
}

/// A pool reads the schema cache its options name, and a blank file is no cache.
#[tokio::test]
async fn a_schema_cache_file_is_loaded() {
    let file = File::new("cache");
    let db = Db::connect(&file.url()).await.unwrap();
    run(
        &db,
        "CREATE TABLE rows_of (id INTEGER PRIMARY KEY, title TEXT)",
    )
    .await;
    assert_eq!(db.columns_hash("rows_of").await.unwrap().len(), 2);
    let size = db.schema_cache_size();
    assert!(size > 0);
    let path = file.0.join("schema_cache.json");
    for (text, entries) in [
        (db.dump_schema_cache().await.unwrap(), size),
        (" \n".to_owned(), 0),
    ] {
        std::fs::write(&path, text).unwrap();
        let options = ConnectOptions::new(file.url())
            .schema_cache_path(&path)
            .lazily_load_schema_cache(true);
        let warm = Db::connect_with(options).await.unwrap();
        assert_eq!(warm.schema_cache_size(), 0, "nothing asked yet");
        assert!(!warm.schema_cache_loaded());
        warm.acquire().await.unwrap().verify().await.unwrap();
        assert!(warm.schema_cache_loaded());
        assert_eq!(warm.schema_cache_size(), entries);
        warm.close().await;
    }
    db.close().await;
}

/// Rails `prepopulate` answers with the size of the pool.
#[tokio::test]
async fn a_pool_opens_its_minimum_when_asked() {
    let file = File::new("prepopulate");
    let options = ConnectOptions::new(file.url())
        .max_connections(5)
        .min_connections(3);
    let db = Db::connect_with(options).await.unwrap();
    assert_eq!(db.prepopulate().await.unwrap(), 3);
    assert_eq!(db.pool_status().size, 3);
    db.close().await;
}

/// A replica sends no write, one that answers with rows included.
#[tokio::test]
async fn a_replica_takes_reads_only() {
    for db in dbs("own_tx_replica").await {
        let replica = db.replica();
        let insert = "INSERT INTO rows_of (title) VALUES ('x') RETURNING id";
        let refused = raw::query::<(i64,)>(insert).one().on(&replica).await;
        assert!(
            matches!(refused, Err(Error::ReadOnly { .. })),
            "{refused:?}"
        );
        assert_eq!(Line::query().count().on(&replica).await.unwrap(), 0);
        db.close().await;
    }
}

/// `on_instantiation` hears of the records read through a role and a held connection.
#[tokio::test]
async fn records_are_counted_whatever_reads_them() {
    for db in dbs("own_tx_counted").await {
        run(&db, "INSERT INTO rows_of (title) VALUES ('x')").await;
        let seen = Log::default();
        let to = seen.clone();
        db.on_instantiation(move |event| {
            to.push(format!("{} {}", event.model(), event.record_count()));
        });
        for role in [Role::Reading, Role::Writing] {
            let on = db.connected_to(role);
            assert_eq!(Line::query().all().on(&on).await.unwrap().len(), 1);
        }
        assert_eq!(seen.all(), ["Line 1", "Line 1"]);
        let held = db.acquire().await.unwrap();
        assert_eq!(Line::query().all().on(&held).await.unwrap().len(), 1);
        assert_eq!(seen.all().len(), 3);
        drop(held);
        db.close().await;
    }
}

/// Rails `PreparedStatementCacheExpired`: only a stale plan makes a pool forget its statements.
#[tokio::test]
async fn an_ordinary_failure_keeps_prepared_statements() {
    for options in targets("own_tx_prepared").await.into_iter().skip(1) {
        let db = Db::connect_with(options.max_connections(2)).await.unwrap();
        run(
            &db,
            "CREATE TABLE rows_of (id BIGSERIAL PRIMARY KEY, title TEXT)",
        )
        .await;
        Line::filter(Line::title.eq("a"))
            .all()
            .on(&db)
            .await
            .unwrap();
        let known = db.prepared_statements().len();
        assert!(known > 0);
        let failed: Result<()> = db
            .transaction(async |tx| {
                raw::query::<(i64,)>("SELECT nothing FROM rows_of")
                    .all()
                    .on(tx)
                    .await?;
                Ok(())
            })
            .await;
        assert!(failed.is_err());
        assert!(db.prepared_statements().len() >= known);
        db.close().await;
    }
}

/// Rails `touch_later`: a touch of the same record takes over what was waiting.
#[tokio::test]
async fn a_touch_takes_over_the_one_that_waited() {
    for db in dbs("own_tx_touch").await {
        shelves(&db).await;
        let shelf = Shelf::new().create().on(&db).await.unwrap();
        let sent = statements(&db);
        db.transaction::<_, _, Error>(async |tx| {
            shelf.touch_columns_later(Shelf::checked_at).on(tx).await?;
            shelf.touch().on(tx).await?;
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(sent.count("UPDATE"), 1, "{:?}", sent.all());
        let now = shelf.reload().on(&db).await.unwrap();
        assert!(now.checked_at.is_some());
        db.close().await;
    }
}

/// A statement that names no executor would leave the transaction the scope opened.
#[tokio::test]
async fn a_statement_beside_an_open_guard_is_refused() {
    for db in dbs("own_tx_beside").await {
        let ran = AtomicUsize::new(0);
        db.scope(async {
            let tx = db.begin().await.unwrap();
            let beside = Line::query().count().await;
            assert!(matches!(beside, Err(Error::Scope(_))), "{beside:?}");
            assert_eq!(Line::query().count().on(&tx).await.unwrap(), 0);
            tx.commit().await.unwrap();
            assert_eq!(Line::query().count().await.unwrap(), 0);
            ran.fetch_add(1, Ordering::Relaxed);
        })
        .await;
        assert_eq!(ran.load(Ordering::Relaxed), 1);
        db.close().await;
    }
}

/// The error of a subscriber is what the statement answers.
#[tokio::test]
async fn a_subscriber_can_fail_a_statement() {
    for db in dbs("own_tx_subscriber").await {
        db.on_statement_fallible(|event| {
            if event.sql().contains("forbidden") {
                return Err(Error::Configuration("not that one".into()));
            }
            Ok(())
        });
        let run = async |sql: &str| raw::execute(sql).run().on(&db).await;
        run("SELECT 1").await.unwrap();
        let refused = run("SELECT 'forbidden'").await.unwrap_err();
        assert!(refused.to_string().contains("not that one"), "{refused}");
        db.close().await;
    }
}

/// Rails `cancel_any_running_query`: a statement of any length ends with an error.
#[tokio::test]
async fn a_running_statement_can_be_cancelled() {
    for db in dbs("own_tx_cancel").await {
        let long = match db.dialect() {
            Dialect::Postgres => "SELECT pg_sleep(60)",
            _ => "WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM n WHERE x < 30000000) SELECT max(x) FROM n",
        };
        for pin in [false, true] {
            let on = if pin {
                db.pinned().await.unwrap()
            } else {
                db.clone()
            };
            let canceller = on.canceller().await.unwrap();
            canceller.cancel().await;
            let started = std::time::Instant::now();
            let task = on.clone();
            let task = tokio::spawn(async move { raw::execute(long).run().on(&task).await });
            let ended = eventually(async || {
                canceller.cancel().await;
                task.is_finished()
            })
            .await;
            assert!(ended, "{:?}: it still runs", db.dialect());
            assert!(
                task.await.unwrap().is_err(),
                "after {:?}",
                started.elapsed()
            );
            if pin {
                on.unpin().await.ok();
            }
        }
        db.close().await;
    }
}

/// Rails `reset!`: the settings of the session are gone, those of the configuration are not.
#[tokio::test]
async fn a_reset_connection_has_no_settings() {
    for db in dbs("own_tx_reset").await.into_iter().skip(1) {
        let connection = db.acquire().await.unwrap();
        let set = async |sql: &str| raw::execute(sql).run().on(&connection).await.unwrap();
        let shown = async || {
            let sql = "SELECT current_setting('statement_timeout')";
            let row = raw::query::<(String,)>(sql).one().on(&connection).await;
            row.unwrap().0
        };
        let before = shown().await;
        set("SET statement_timeout TO 98765").await;
        assert_eq!(shown().await, "98765ms");
        connection.reset().await.unwrap();
        assert_eq!(shown().await, before);
        drop(connection);
        db.close().await;
    }
}

/// `reconnect!` opens another session, and brings back a connection that was closed.
#[tokio::test]
async fn a_connection_can_be_opened_again() {
    for db in dbs("own_tx_reconnect").await {
        let connection = db.acquire().await.unwrap();
        if db.dialect() == Dialect::Postgres {
            let sql = "SELECT pg_backend_pid()::int8";
            let pid = async || {
                let row = raw::query::<(i64,)>(sql).one().on(&connection).await;
                row.unwrap().0
            };
            let before = pid().await;
            connection.reconnect().await.unwrap();
            assert_ne!(pid().await, before);
        }
        connection.disconnect().await;
        assert!(!connection.is_active().await);
        connection.reconnect().await.unwrap();
        assert!(connection.is_active().await, "{:?}", db.dialect());
        drop(connection);
        db.close().await;
    }
}

/// The times a write stamps come from the clock of the pool.
#[tokio::test]
async fn a_write_is_stamped_by_the_clock_of_the_pool() {
    let noon = Timestamp::from_timestamp(1_700_000_000, 123_456_789).unwrap();
    for options in targets("own_tx_clock").await {
        let options = options.max_connections(1).clock(FixedClock(noon));
        let db = Db::connect_with(options).await.unwrap();
        shelves(&db).await;
        let shelf = Shelf::new().create().on(&db).await.unwrap();
        let stamped = shelf.reload().on(&db).await.unwrap().updated_at;
        assert_eq!(stamped.timestamp_micros(), noon.timestamp_micros());
        assert_eq!(
            Executor::now(&db).timestamp_micros(),
            noon.timestamp_micros()
        );
        db.close().await;
    }
}

/// `rails db:create` makes the directories a `SQLite` file lies in.
#[tokio::test]
async fn a_sqlite_database_is_created_with_its_directory() {
    let file = File::new("created");
    let path = file.0.join("deep/er/app.db");
    let url = format!("sqlite://{}", path.display());
    assert!(Db::create_database(&url, None).await.unwrap());
    assert!(path.exists());
    assert!(!Db::create_database(&url, None).await.unwrap(), "it exists");
}

/// A migration under a running app: PostgreSQL refuses a prepared statement whose table changed. Outside a transaction
/// it is prepared and sent again; inside one the error says that running the transaction again helps.
#[tokio::test]
async fn a_statement_prepared_before_a_migration() {
    for options in targets("own_tx_plan").await.into_iter().skip(1) {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        run(
            &db,
            "CREATE TABLE rows_of (id bigserial PRIMARY KEY, title text)",
        )
        .await;
        run(&db, "INSERT INTO rows_of (title) VALUES ('a')").await;
        let read = async |db: &Db| {
            raw::query::<(i64, String)>("SELECT * FROM rows_of WHERE id = $1")
                .bind(1)
                .all()
                .on(db)
                .await
        };
        let widen = async |to: &str| {
            run(
                &db,
                &format!("ALTER TABLE rows_of ALTER COLUMN title TYPE {to}"),
            )
            .await
        };
        read(&db).await.unwrap();
        widen("varchar(20)").await;
        assert_eq!(read(&db).await.unwrap(), [(1, "a".to_owned())]);

        widen("varchar(30)").await;
        let in_one = async || {
            db.transaction(async |tx| {
                raw::query::<(i64, String)>("SELECT * FROM rows_of WHERE id = $1")
                    .bind(1)
                    .all()
                    .on(tx)
                    .await
            })
            .await
        };
        let refused = in_one().await.unwrap_err();
        let Error::PreparedStatementCacheExpired(error) = &refused else {
            panic!("{refused:?}");
        };
        assert_eq!(error.code.as_deref(), Some("0A000"));
        assert!(refused
            .to_string()
            .contains("cached plan must not change result type"));
        assert!(refused.statement().unwrap().contains("rows_of"));
        assert!(refused.is_retryable());
        assert_eq!(in_one().await.unwrap().len(), 1);
    }
}
