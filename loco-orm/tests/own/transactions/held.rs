//! What a connection, a nested block and a routed or background read keep to.
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{
    raw, Connection, Current, Db, Dialect, Error, Isolation, Protection, Retry, TxOptions,
};

use super::blocks::{Note, Post};
use super::connections::Line;
use super::handles::Entry;
use super::{count, dbs, run, statements, targets, Log};

const ADD: &str = "INSERT INTO rows_of (title) VALUES ('x')";

async fn add(on: &impl loco_orm::Primary) -> Result<()> {
    raw::execute(ADD).run().on(on).await.map(|_| ())
}

fn apart() -> TxOptions {
    TxOptions::new().joinable(false)
}

/// Rails names a savepoint by how deep it is, whichever way its block was opened.
#[tokio::test]
async fn a_savepoint_is_named_by_its_depth_in_blocks_too() {
    for db in dbs("own_hl_depth").await {
        db.transaction_with::<_, _, Error>(apart(), async |tx| {
            tx.transaction_with::<_, _, Error>(apart(), async |one| {
                assert_eq!(one.savepoint_name(), "active_record_1");
                one.transaction_with::<_, _, Error>(apart(), async |two| {
                    assert_eq!(two.savepoint_name(), "active_record_2");
                    two.transaction::<_, _, Error>(async |three| {
                        assert_eq!(three.savepoint_name(), "active_record_3");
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
        // Blocks of the handle itself, inside one another.
        db.transaction_with::<_, _, Error>(apart(), async |_| {
            db.transaction_with::<_, _, Error>(apart(), async |one| {
                let below = one.begin_savepoint().await?;
                assert_eq!(below.savepoint_name(), "active_record_2");
                below.commit().await?;
                one.transaction_with::<_, _, Error>(apart(), async |two| {
                    assert_eq!(two.savepoint_name(), "active_record_2");
                    Ok(())
                })
                .await?;
                db.transaction_with::<_, _, Error>(apart(), async |two| {
                    let below = two.begin_savepoint().await?;
                    assert_eq!(below.savepoint_name(), "active_record_3");
                    below.commit().await
                })
                .await
            })
            .await
        })
        .await
        .unwrap();
        db.close().await;
    }
}

/// A block runs again only while there is time left, and only after a failure that may pass.
#[tokio::test]
async fn a_block_runs_again_within_its_deadline() {
    for db in dbs("own_hl_deadline").await {
        for (budget, fails, times) in [
            (
                Duration::from_secs(60),
                (|| Error::Deadlock) as fn() -> Error,
                3,
            ),
            (Duration::ZERO, || Error::Deadlock, 1),
            (Duration::from_secs(60), || Error::RolledBack, 1),
        ] {
            let ran = AtomicU32::new(0);
            let options = TxOptions::new().retry(Retry::times(2).deadline(budget));
            let out: Result<()> = db
                .transaction_with(options, async |_| {
                    ran.fetch_add(1, Ordering::Relaxed);
                    Err(fails())
                })
                .await;
            assert!(out.is_err());
            assert_eq!(ran.load(Ordering::Relaxed), times, "{budget:?} {out:?}");
        }
        db.close().await;
    }
}

/// `begin_savepoint` sends its `SAVEPOINT` at once; a block waits for its first statement.
#[tokio::test]
async fn a_savepoint_asked_for_is_sent_at_once() {
    for db in dbs("own_hl_sent").await {
        let sent = statements(&db);
        let tx = db.begin_with(TxOptions::new().lazy()).await.unwrap();
        add(&tx).await.unwrap();
        tx.transaction_with::<_, _, Error>(apart(), async |_| Ok(()))
            .await
            .unwrap();
        assert_eq!(sent.count("SAVEPOINT"), 0);
        let savepoint = tx.begin_savepoint().await.unwrap();
        assert_eq!(sent.count("SAVEPOINT"), 1);
        savepoint.commit().await.unwrap();
        tx.rollback().await.unwrap();
        db.close().await;
    }
}

/// A nested block that did nothing leaves the transaction as if it had not been there: the next one needs no
/// `SAVEPOINT` either.
#[tokio::test]
async fn an_empty_block_does_not_count_as_work() {
    for db in dbs("own_hl_empty").await {
        let sent = statements(&db);
        db.transaction_with::<_, _, Error>(apart(), async |tx| {
            tx.transaction::<_, _, Error>(async |_| Ok(())).await?;
            tx.transaction::<_, _, Error>(async |inner| add(inner).await)
                .await
        })
        .await
        .unwrap();
        assert_eq!(sent.count("SAVEPOINT"), 0, "{:?}", sent.all());
        assert_eq!(count(&db, "rows_of").await, 1);
        db.close().await;
    }
}

/// A savepoint guard dropped just before the commit takes its rows back all the same.
#[tokio::test]
async fn a_savepoint_dropped_before_the_commit_is_undone() {
    for db in dbs("own_hl_dropped").await {
        let tx = db.begin().await.unwrap();
        add(&tx).await.unwrap();
        let savepoint = tx.begin_savepoint().await.unwrap();
        add(&savepoint).await.unwrap();
        add(&savepoint).await.unwrap();
        drop(savepoint);
        tx.commit().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 1);
        db.close().await;
    }
}

/// Rails `current_transaction.uuid` and `.isolation`: a pinned handle is inside a transaction, a pool is not.
#[tokio::test]
async fn a_pinned_handle_has_the_uuid_of_its_transaction() {
    for db in dbs("own_hl_uuid").await {
        assert_eq!(db.transaction_uuid(), None);
        assert_eq!(db.transaction_isolation(), None);
        let pinned = db.pinned().await.unwrap();
        let uuid = pinned.transaction_uuid().unwrap();
        assert_eq!(uuid.len(), 36);
        assert_eq!(pinned.clone().transaction_uuid(), Some(uuid.clone()));
        assert_eq!(pinned.transaction_isolation(), None);
        pinned.unpin().await.unwrap();
        let again = db.pinned().await.unwrap();
        assert_ne!(again.transaction_uuid(), Some(uuid));
        again.unpin().await.unwrap();
        if db.dialect() == Dialect::Postgres {
            let strict = db.with_default_isolation(Isolation::Serializable).unwrap();
            let pinned = strict.pinned().await.unwrap();
            assert_eq!(
                pinned.transaction_isolation(),
                Some(Isolation::Serializable)
            );
            pinned.unpin().await.unwrap();
        }
        db.close().await;
    }
}

/// A held connection that failed or was interrupted has no last use: it is checked before its next statement.
#[tokio::test]
async fn an_interrupted_connection_is_not_trusted() {
    for options in targets("own_hl_trust").await.into_iter().skip(1) {
        let admin = Db::connect_with(options.clone()).await.unwrap();
        let db = Db::connect_with(options).await.unwrap();
        let used = |connection: &Connection| connection.seconds_since_last_activity().is_some();

        let connection = db.acquire().await.unwrap();
        raw::execute("SELECT 1")
            .run()
            .on(&connection)
            .await
            .unwrap();
        assert!(used(&connection));
        raw::execute("SELECT nothing")
            .run()
            .on(&connection)
            .await
            .unwrap_err();
        assert!(used(&connection), "a query error is an answer");
        super::connections::kill(&connection, &admin).await;
        let lost = raw::execute("SELECT 1").run().on(&connection).await;
        assert!(
            matches!(lost, Err(Error::ConnectionLost { .. })),
            "{lost:?}"
        );
        assert!(!used(&connection));
        drop(connection);

        let connection = db.acquire().await.unwrap();
        raw::execute("SELECT 1")
            .run()
            .on(&connection)
            .await
            .unwrap();
        let slow = raw::execute("SELECT pg_sleep(20)");
        let cut = tokio::time::timeout(Duration::from_millis(100), slow.run().on(&connection));
        assert!(cut.await.is_err());
        assert!(!used(&connection) && !connection.is_verified());
        drop(connection);
        db.close().await;
        admin.close().await;
    }
}

/// A retired connection is closed instead of going back to the pool.
#[tokio::test]
async fn a_retired_connection_does_not_come_back() {
    let pid = async |on: &Connection| {
        let sql = "SELECT pg_backend_pid()";
        raw::query::<(i32,)>(sql).one().on(on).await.unwrap().0
    };
    for options in targets("own_hl_retire").await.into_iter().skip(1) {
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        let mut seen = Vec::new();
        for retire in [false, true, false] {
            let connection = db.acquire().await.unwrap();
            seen.push(pid(&connection).await);
            if retire {
                connection.retire().await;
            }
        }
        assert_eq!(seen[0], seen[1]);
        assert_ne!(seen[1], seen[2]);
        db.close().await;
    }
}

/// PostgreSQL refuses a prepared `SELECT *` whose table changed; the pool then forgets its statements, so the
/// next transaction can read again.
#[tokio::test]
async fn a_stale_prepared_statement_is_forgotten() {
    for options in targets("own_hl_stale").await.into_iter().skip(1) {
        let admin = Db::connect_with(options.clone()).await.unwrap();
        let db = Db::connect_with(options.max_connections(1)).await.unwrap();
        run(&db, "CREATE TABLE rows_of (title TEXT)").await;
        let read = async || {
            db.transaction::<_, _, Error>(async |tx| {
                raw::query::<(Option<String>,)>("SELECT * FROM rows_of")
                    .all()
                    .on(tx)
                    .await
            })
            .await
        };
        read().await.unwrap();
        run(
            &admin,
            "ALTER TABLE rows_of ALTER COLUMN title TYPE varchar(40)",
        )
        .await;
        read().await.unwrap_err();
        read().await.unwrap();
        db.close().await;
        admin.close().await;
    }
}

/// `load_async` runs in the background where the pool has a second connection, and on first read where not.
#[tokio::test]
async fn a_query_loads_in_the_background_when_the_pool_can() {
    for options in targets("own_hl_async").await.into_iter().skip(1) {
        for (connections, background) in [(2, true), (1, false)] {
            let options = options.clone().max_connections(connections);
            let db = Db::connect_with(options).await.unwrap();
            run(
                &db,
                "CREATE TABLE IF NOT EXISTS rows_of (id BIGINT, title TEXT)",
            )
            .await;
            let mut rows = Line::query().load_async().on(&db).await.unwrap();
            assert_eq!(rows.is_background(), background);
            assert!(rows.get().await.unwrap().is_empty());
            db.close().await;
        }
    }
}

/// Rails cancels what `load_async` started when the request that started it is over.
#[tokio::test]
async fn a_background_query_ends_with_its_request() {
    for db in dbs("own_hl_cancel").await {
        let mut kept = db
            .with_executor(async || Line::query().load_async().on(&db).await)
            .await
            .unwrap();
        let late = kept.get().await.err();
        assert!(matches!(late, Some(Error::AsyncCanceled)), "{late:?}");
        db.close().await;
    }
}

/// `on_instantiation` hears of the records a replica reads.
#[tokio::test]
async fn a_replica_reports_its_records() {
    for db in dbs("own_hl_replica").await {
        add(&db).await.unwrap();
        let seen = Log::default();
        let to = seen.clone();
        db.on_instantiation(move |event| to.push(event.model().to_owned()));
        let replica = db.replica();
        Entry::query().all().on(&replica).await.unwrap();
        assert_eq!(seen.all(), ["Entry"]);
        db.close().await;
    }
}

/// `columns_hash` reads a table once.
#[tokio::test]
async fn the_columns_of_a_table_are_read_once() {
    for db in dbs("own_hl_columns").await {
        assert!(!db.columns_hash_cached("rows_of"));
        db.columns_hash("rows_of").await.unwrap();
        assert!(db.columns_hash_cached("rows_of"));
        let sent = statements(&db);
        assert_eq!(db.columns_hash("rows_of").await.unwrap().len(), 2);
        assert_eq!(sent.all(), [""; 0]);
        db.close().await;
    }
}

/// A request that leaves a transaction open keeps the connection it leased.
#[tokio::test]
async fn an_open_transaction_keeps_the_connection_of_a_request() {
    for options in targets("own_hl_lease").await.into_iter().skip(1) {
        let db = Db::connect_with(options.max_connections(2)).await.unwrap();
        let pool = db.connection_pool();
        let open = db
            .with_executor::<_, Error>(async || {
                pool.lease_connection().await?;
                let tx = db.begin().await?;
                raw::execute("SELECT 1").run().on(&tx).await?;
                Ok(tx)
            })
            .await
            .unwrap();
        assert!(pool.active_connection());
        open.rollback().await.unwrap();
        pool.release_connection();
        db.close().await;
    }
}

/// `no_touching_all` holds inside the transaction a save opens, whatever the parent.
#[tokio::test]
async fn a_save_under_no_touching_at_all_leaves_its_parent() {
    const THEN: &str = "2001-02-03T04:05:06Z";
    for db in dbs("own_hl_untouched").await {
        let (id, time) = match db.dialect() {
            Dialect::Postgres => ("BIGSERIAL PRIMARY KEY", "TIMESTAMPTZ"),
            _ => ("INTEGER PRIMARY KEY", "TEXT"),
        };
        for sql in [
            format!("CREATE TABLE own_posts (id {id}, updated_at {time} NOT NULL)"),
            format!("CREATE TABLE own_notes (id {id}, post_id BIGINT NOT NULL)"),
            format!("INSERT INTO own_posts (updated_at) VALUES ('{THEN}')"),
        ] {
            run(&db, &sql).await;
        }
        let post = async || Post::query().first().on(&db).await.unwrap().unwrap();
        let first = post().await;
        let quiet = db.no_touching_all();
        let note = Note::new().set(Note::post_id, first.id).create();
        note.on(&quiet).await.unwrap();
        assert_eq!(post().await.updated_at, first.updated_at);
        db.close().await;
    }
}

/// Whether a statement of the block in scope may write, and which database it goes to.
#[tokio::test]
async fn the_current_block_knows_its_database_and_whether_it_may_write() {
    let mut keys = Vec::new();
    for db in dbs("own_hl_current").await {
        let key = db
            .scope(async {
                let outside = Current::get().unwrap();
                assert!(!outside.__refuses_writes());
                let key = outside.__pool_key().unwrap();
                let options = match db.dialect() {
                    Dialect::Postgres => TxOptions::new().read_only(),
                    _ => TxOptions::new(),
                };
                db.transaction_with::<_, _, Error>(options, async |_| {
                    let inside = Current::get()?;
                    assert_eq!(inside.__refuses_writes(), db.dialect() == Dialect::Postgres);
                    assert!(inside.__pool_key().unwrap().ptr_eq(&key));
                    Ok(())
                })
                .await
                .unwrap();
                key
            })
            .await;
        keys.push(key);
        db.close().await;
    }
    if let [one, other] = &keys[..] {
        assert!(!one.ptr_eq(other));
    }
}

/// `with_lock` without a handle opens its transaction on the database in scope.
#[tokio::test]
async fn with_lock_runs_on_the_database_in_scope() {
    for db in dbs("own_hl_lock").await {
        add(&db).await.unwrap();
        db.scope(async {
            let entry = Entry::query().first().await.unwrap().unwrap();
            let title = entry
                .with_lock(async |tx, entry: Entry| {
                    entry
                        .change()
                        .set(Entry::title, "locked")
                        .update()
                        .on(tx)
                        .await?;
                    Ok::<_, Error>(entry.title)
                })
                .await
                .unwrap();
            assert_eq!(title.as_deref(), Some("x"));
            let after = Entry::query().first().await.unwrap().unwrap();
            assert_eq!(after.title.as_deref(), Some("locked"));
        })
        .await;
        db.close().await;
    }
}

#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl tracing::Subscriber for Heard {
    fn enabled(&self, of: &tracing::Metadata<'_>) -> bool {
        of.target() == "loco_orm::sql"
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        struct Text(String);
        impl tracing::field::Visit for Text {
            fn record_debug(&mut self, _: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                self.0 += &format!("{value:?}");
            }
        }
        let mut text = Text(String::new());
        event.record(&mut text);
        self.0.lock().unwrap().push(text.0);
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// `log_statements` writes each statement with its name, its time and its values.
#[tokio::test]
async fn statements_are_logged_when_asked() {
    for db in dbs("own_hl_log").await {
        let heard = Heard::default();
        let _guard = tracing::subscriber::set_default(heard.clone());
        let read = async || Entry::filter(Entry::title.eq("tea")).all().on(&db).await;
        read().await.unwrap();
        assert!(heard.0.lock().unwrap().is_empty());
        db.log_statements();
        read().await.unwrap();
        let lines = heard.0.lock().unwrap().clone();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("Entry Load ("), "{lines:?}");
        assert!(lines[0].contains("tea"), "{lines:?}");
        db.close().await;
    }
}

/// A statement the caller wrote gets no savepoint on a pin; a write of the ORM gets one.
#[tokio::test]
async fn only_a_write_of_the_orm_is_protected_on_a_pin() {
    for db in dbs("own_hl_raw").await {
        let pinned = db.pinned().await.unwrap();
        let sent = statements(&db);
        add(&pinned).await.unwrap();
        assert_eq!(sent.count("SAVEPOINT"), 0, "{:?}", sent.all());
        let titled = Entry::filter(Entry::title.eq("x"));
        let write = titled.change().set(Entry::title, "y").update_all();
        assert_eq!(write.on(&pinned).await.unwrap(), 1);
        assert_eq!(sent.count("SAVEPOINT"), 1, "{:?}", sent.all());
        pinned.unpin().await.unwrap();
        db.close().await;
    }
}

/// A transaction begun on a protected session is protected too, and the session says what it refused.
#[tokio::test]
async fn a_transaction_on_a_protected_session_cannot_end_it() {
    for db in dbs("own_hl_guarded").await {
        let session = db.pinned_protected(Protection::Sandbox).await.unwrap();
        let tx = session.begin().await.unwrap();
        add(&tx).await.unwrap();
        raw::execute("COMMIT").run().on(&tx).await.unwrap_err();
        assert_eq!(session.take_refusals().len(), 1);
        drop(tx);
        session.unpin().await.unwrap();
        assert_eq!(count(&db, "rows_of").await, 0);
        db.close().await;
    }
}

/// Were its transaction ended after all, a protected session on PostgreSQL would still be read-only.
#[tokio::test]
async fn a_protected_session_is_read_only_for_the_server_too() {
    for db in dbs("own_hl_server").await.into_iter().skip(1) {
        for protection in [Protection::ReadOnly, Protection::Sandbox] {
            let session = db.pinned_protected(protection).await.unwrap();
            let sql = "SELECT current_setting('default_transaction_read_only')";
            let set = raw::query::<(String,)>(sql).one().on(&session).await;
            assert_eq!(set.unwrap().0, "on");
            session.unpin().await.unwrap();
        }
        db.close().await;
    }
}

/// A database name may be percent-encoded in a URL, and a stray `%` is itself.
#[tokio::test]
async fn a_database_name_in_a_url_is_decoded() {
    let Ok(server) = super::common::pg_server_url() else {
        return;
    };
    let server = server.trim_start_matches("postgres://");
    let server = format!("postgres://{}", server.split('/').next().unwrap());
    for (path, name) in [
        ("%6eowhere_own", "nowhere_own"),
        ("nowhere%5fown", "nowhere_own"),
    ] {
        let error = Db::connect(&format!("{server}/{path}")).await.err();
        assert!(
            matches!(&error, Some(Error::NoDatabase { name: n, .. }) if n == name),
            "{error:?}"
        );
    }
    for path in ["nowhere_own%", "nowhere_own%4"] {
        assert!(Db::connect(&format!("{server}/{path}")).await.is_err());
    }
}

/// `with_lock` inside a savepoint opens the next one down.
#[tokio::test]
async fn with_lock_in_a_savepoint_nests() {
    for db in dbs("own_hl_nested_lock").await {
        add(&db).await.unwrap();
        let tx = db.begin().await.unwrap();
        let entry = Entry::query().first().on(&tx).await.unwrap().unwrap();
        let savepoint = tx.begin_savepoint().await.unwrap();
        savepoint
            .with_lock(&entry, TxOptions::new(), async |inner, _| {
                let below = inner.begin_savepoint().await?;
                assert_eq!(below.savepoint_name(), "active_record_3");
                below.commit().await
            })
            .await
            .unwrap();
        savepoint.commit().await.unwrap();
        tx.commit().await.unwrap();
        db.close().await;
    }
}

/// `with_lock` takes the row lock its options name, on each handle that has it.
#[tokio::test]
async fn with_lock_takes_the_lock_it_is_given() {
    for db in dbs("own_hl_mode").await {
        add(&db).await.unwrap();
        let entry = Entry::query().first().on(&db).await.unwrap().unwrap();
        let shared = || TxOptions::new().lock_for_share().lock_nowait();
        let postgres = db.dialect() == Dialect::Postgres;
        let sent = statements(&db);
        let locks = |clause: &str| {
            let last = sent.all().pop().unwrap();
            assert_eq!(last.ends_with(clause), postgres, "{clause}: {last}");
            assert!(last.starts_with("SELECT"), "{last}");
        };
        db.with_lock(&entry, TxOptions::new().lock_nowait(), async |tx, _| {
            locks(" FOR UPDATE NOWAIT");
            tx.with_lock(&entry, shared(), async |sp, _| {
                locks(" FOR SHARE NOWAIT");
                sp.with_lock(&entry, TxOptions::new().lock_for_share(), async |_, _| {
                    locks(" FOR SHARE");
                    Ok::<_, Error>(())
                })
                .await
            })
            .await?;
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
        db.close().await;
    }
}

/// Code written for any handle opens the next savepoint when it is given one.
#[tokio::test]
async fn a_transaction_in_a_savepoint_is_the_next_savepoint() {
    for db in dbs("own_hl_next").await {
        let tx = db.begin().await.unwrap();
        let savepoint = tx.begin_savepoint().await.unwrap();
        let name = Transact::transaction(&savepoint, async |inner| {
            Ok::<_, Error>(inner.savepoint_name().to_owned())
        });
        assert_eq!(name.await.unwrap(), "active_record_2");
        savepoint.commit().await.unwrap();
        tx.commit().await.unwrap();
        db.close().await;
    }
}

/// A transaction nobody ended is rolled back, and the log says so.
#[tokio::test]
async fn a_dropped_transaction_reports_its_rollback() {
    for db in dbs("own_hl_dropped").await {
        let log = statements(&db);
        let tx = db.begin().await.unwrap();
        add(&tx).await.unwrap();
        drop(tx);
        assert_eq!(count(&db, "rows_of").await, 0);
        assert_eq!(log.count("ROLLBACK"), 1, "{:?}", log.all());
        db.close().await;
    }
}

/// Rails' `SQLite3Adapter`: a configuration without a file names what is missing.
#[tokio::test]
async fn a_sqlite_url_names_a_file() {
    for url in ["sqlite:", "sqlite://", "sqlite://?mode=rwc"] {
        let refused = Db::connect(url).await.err().unwrap().to_string();
        assert!(refused.contains("No database file specified"), "{refused}");
    }
}
