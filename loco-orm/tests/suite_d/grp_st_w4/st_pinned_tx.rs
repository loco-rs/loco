//! Transactions on a pinned `Db` (Rails' transactional tests): each is a savepoint on the test's
//! connection, for `begin()` as for `transaction(..)`, and nothing the code under test does
//! reaches another connection. SQLite on a file, then PostgreSQL when `ORM_PG_URL` is set.

use super::{common, scratch};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, Dialect, Role, TxOptions};

#[model(table_name = "ptx_rows")]
pub struct TxRow {
    pub id: Id<TxRow>,
    pub title: String,
}

/// The same table, saved with callbacks: the ones that run after a write write again.
#[model(table_name = "ptx_rows", callbacks)]
pub struct Loud {
    pub id: Id<Loud>,
    pub title: String,
}

impl Callbacks for Loud {
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        if self.title.starts_with("loud") {
            // No `.on`: it runs where the caller's statements do.
            create(&format!("echo of {}", self.title)).await?;
        }
        Ok(())
    }
}

async fn create(title: &str) -> Result<TxRow> {
    TxRow::new().set(TxRow::title, title).create().await
}

async fn schema(db: &Db) -> Result<()> {
    let pk = match db.dialect() {
        Dialect::Sqlite => "INTEGER PRIMARY KEY AUTOINCREMENT",
        _ => "bigserial PRIMARY KEY",
    };
    for sql in [
        "DROP TABLE IF EXISTS ptx_rows".to_owned(),
        format!("CREATE TABLE ptx_rows (id {pk}, title TEXT NOT NULL UNIQUE)"),
        "INSERT INTO ptx_rows (title) VALUES ('kept')".to_owned(),
    ] {
        raw::execute(&sql).run().on(db).await?;
    }
    Ok(())
}

async fn add(db: &Db, title: &str) -> Result<TxRow> {
    TxRow::new().set(TxRow::title, title).create().on(db).await
}

async fn titles(db: &Db) -> Vec<String> {
    TxRow::query()
        .order(TxRow::id.asc())
        .pluck(TxRow::title)
        .on(db)
        .await
        .unwrap()
}

/// What the pool holds: only what was there before the pin.
async fn untouched(db: &Db) {
    assert_eq!(
        titles(db).await,
        ["kept"],
        "the shared database is unchanged"
    );
}

/// Run `f` on a pinned handle of a fresh schema, on each database.
async fn each(name: &str, f: impl AsyncFn(&Db, &Db)) {
    let path = scratch::path(format!("{name}_{}.db", std::process::id()));
    let url = format!("sqlite://{}?mode=rwc", path.to_path_buf().display());
    let sqlite = Db::connect(&url).await.unwrap();
    for db in [Some(sqlite), common::pg(name).await].into_iter().flatten() {
        schema(&db).await.unwrap();
        let pinned = db.pinned().await.unwrap();
        f(&pinned, &db).await;
        if pinned.is_pinned() {
            pinned.unpin().await.unwrap();
        }
        untouched(&db).await;
    }
}

/// The transaction-control statements sent on `db` from now on.
fn control(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    db.on_statement(move |event| {
        let sql = event.sql();
        if ["BEGIN", "COMMIT", "ROLLBACK", "SAVEPOINT", "RELEASE"]
            .iter()
            .any(|word| sql.starts_with(word))
        {
            sink.lock().unwrap().push(sql.to_owned());
        }
    });
    seen
}

#[tokio::test]
async fn begin_is_a_savepoint() {
    each("ptx_begin", async |db, _| {
        add(db, "before").await.unwrap();
        let seen = control(db);

        // It sees the test's rows, and a commit leaves its own to the test.
        let tx = db.begin().await.unwrap();
        assert_eq!(TxRow::query().count().on(&tx).await.unwrap(), 2);
        TxRow::new()
            .set(TxRow::title, "committed")
            .create()
            .on(&tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();

        let tx = db.begin().await.unwrap();
        TxRow::new()
            .set(TxRow::title, "undone")
            .create()
            .on(&tx)
            .await
            .unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(titles(db).await, ["kept", "before", "committed"]);
        let sent = seen.lock().unwrap().clone();
        assert_eq!(
            sent,
            [
                "SAVEPOINT loco_test_2",
                "RELEASE SAVEPOINT loco_test_2",
                "SAVEPOINT loco_test_3",
                "ROLLBACK TO SAVEPOINT loco_test_3"
            ]
        );

        // Dropped: undone before the next statement.
        {
            let tx = db.begin().await.unwrap();
            TxRow::new()
                .set(TxRow::title, "dropped")
                .create()
                .on(&tx)
                .await
                .unwrap();
        }
        assert_eq!(titles(db).await, ["kept", "before", "committed"]);
    })
    .await;
}

#[tokio::test]
async fn nested_transactions_end_one_level_at_a_time() {
    each("ptx_nested", async |db, _| {
        db.transaction(async |tx| {
            create("outer").await?;
            let inner: Result<()> = tx
                .transaction(async |_| {
                    create("inner").await?;
                    Err(Error::Configuration("undo".into()))
                })
                .await;
            assert!(inner.is_err());
            create("after").await?;
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
        assert_eq!(titles(db).await, ["kept", "outer", "after"]);

        // Guards of one task nest, and may end in any order.
        let outer = db.begin().await.unwrap();
        let inner = db.begin().await.unwrap();
        add(db, "bare").await.unwrap();
        inner.commit().await.unwrap();
        outer.rollback().await.unwrap();
        assert_eq!(titles(db).await, ["kept", "outer", "after"]);

        let outer = db.begin().await.unwrap();
        let inner = db.begin().await.unwrap();
        outer.commit().await.unwrap();
        inner.commit().await.unwrap();

        let outer = db.begin().await.unwrap();
        let inner = db.begin().await.unwrap();
        outer.rollback().await.unwrap();
        let error = inner.commit().await.unwrap_err();
        assert!(error.to_string().contains("rolled back"), "{error}");
        add(db, "last").await.unwrap();
        assert_eq!(titles(db).await, ["kept", "outer", "after", "last"]);
    })
    .await;
}

#[tokio::test]
async fn commit_callbacks_run_when_the_savepoint_ends() {
    each("ptx_callbacks", async |db, _| {
        let seen: Arc<Mutex<Vec<&str>>> = Arc::default();
        let note = |what: &'static str| {
            let seen = Arc::clone(&seen);
            move || seen.lock().unwrap().push(what)
        };
        let tx = db.begin().await.unwrap();
        tx.after_commit(note("commit"));
        tx.after_rollback(note("never"));
        assert!(seen.lock().unwrap().is_empty());
        tx.commit().await.unwrap();
        assert_eq!(*seen.lock().unwrap(), ["commit"]);

        let tx = db.begin().await.unwrap();
        tx.after_commit(note("never"));
        tx.after_rollback(note("rollback"));
        tx.rollback().await.unwrap();
        assert_eq!(*seen.lock().unwrap(), ["commit", "rollback"]);

        db.transaction(async |tx| {
            tx.transaction(async |inner| {
                inner.after_commit(note("inner"));
                Ok::<_, Error>(())
            })
            .await?;
            assert_eq!(seen.lock().unwrap().len(), 2, "not before the outer one");
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
        assert_eq!(*seen.lock().unwrap(), ["commit", "rollback", "inner"]);
    })
    .await;
}

#[tokio::test]
async fn a_failed_write_undoes_only_itself() {
    each("ptx_unique", async |db, _| {
        let unique = |error: Error| {
            assert!(matches!(error, Error::UniqueViolation { .. }), "{error}");
        };
        let row = add(db, "a").await.unwrap();
        unique(add(db, "a").await.unwrap_err());
        let loud = |title: &str| Loud::new().set(Loud::title, title).create();
        unique(loud("a").on(db).await.unwrap_err());
        unique(
            row.change()
                .set(TxRow::title, "kept")
                .update()
                .on(db)
                .await
                .unwrap_err(),
        );
        unique(
            TxRow::query()
                .all_rows()
                .change()
                .set(TxRow::title, "same")
                .update_all()
                .on(db)
                .await
                .unwrap_err(),
        );
        // In a transaction the failed statement ends that transaction, as outside tests.
        let failed = db
            .transaction(async |_| {
                create("b").await?;
                create("b").await.map(drop)
            })
            .await;
        unique(failed.unwrap_err());
        add(db, "c").await.unwrap();
        assert_eq!(titles(db).await, ["kept", "a", "c"]);
    })
    .await;
}

/// Rails opens no savepoint for `execute`: on PostgreSQL the test's transaction is lost.
#[tokio::test]
async fn a_failed_raw_statement_is_as_in_rails() {
    each("ptx_raw", async |db, _| {
        let seen = control(db);
        let error = raw::execute("INSERT INTO ptx_rows (title) VALUES ('kept')")
            .run()
            .on(db)
            .await
            .unwrap_err();
        assert!(matches!(error, Error::UniqueViolation { .. }), "{error}");
        assert!(seen.lock().unwrap().is_empty());
        let next = add(db, "next").await;
        assert_eq!(next.is_err(), db.dialect() == Dialect::Postgres);
    })
    .await;
}

#[tokio::test]
async fn callbacks_run_inside_the_open_transaction() {
    each("ptx_hooks", async |db, _| {
        Loud::new()
            .set(Loud::title, "loud a")
            .create()
            .on(db)
            .await
            .unwrap();
        db.scope(async {
            Loud::new().set(Loud::title, "loud b").create().await?;
            Loud::new().set(Loud::title, "loud c").create().on(db).await
        })
        .await
        .unwrap();
        assert_eq!(
            titles(db).await,
            [
                "kept",
                "loud a",
                "echo of loud a",
                "loud b",
                "echo of loud b",
                "loud c",
                "echo of loud c"
            ]
        );
    })
    .await;
}

#[tokio::test]
async fn other_tasks_wait_for_an_open_transaction() {
    each("ptx_wait", async |db, _| {
        let tx = db.begin().await.unwrap();
        let other = db.clone();
        let task = tokio::spawn(async move { add(&other, "waited").await });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(
            !task.is_finished(),
            "it would write inside this transaction"
        );
        TxRow::new()
            .set(TxRow::title, "mine")
            .create()
            .on(&tx)
            .await
            .unwrap();
        tx.rollback().await.unwrap();
        task.await.unwrap().unwrap();
        assert_eq!(titles(db).await, ["kept", "waited"], "it was not undone");

        // Many at once, each in a transaction of its own.
        let tasks: Vec<_> = (0..20)
            .map(|n| {
                let db = db.clone();
                tokio::spawn(async move {
                    db.transaction(async |_| {
                        create(&format!("t{n}")).await?;
                        tokio::task::yield_now().await;
                        create(&format!("u{n}")).await?;
                        if n % 2 == 0 {
                            return Err(Error::RolledBack);
                        }
                        Ok(())
                    })
                    .await
                })
            })
            .collect();
        for (n, task) in tasks.into_iter().enumerate() {
            assert_eq!(task.await.unwrap().is_err(), n % 2 == 0);
        }
        assert_eq!(titles(db).await.len(), 2 + 20);
    })
    .await;
}

/// A transaction that waits for a task that needs the connection says so instead of hanging.
#[tokio::test]
async fn waiting_for_a_task_inside_a_transaction_is_an_error() {
    each("ptx_deadlock", async |db, _| {
        let error = db
            .transaction(async |_| {
                let other = db.clone();
                tokio::spawn(async move { add(&other, "x").await })
                    .await
                    .unwrap()
            })
            .await
            .unwrap_err();
        assert!(error.to_string().contains("transaction block"), "{error}");
        add(db, "after").await.unwrap();
    })
    .await;
}

#[tokio::test]
async fn nothing_leaves_the_connection() {
    each("ptx_leaks", async |db, _| {
        add(db, "a").await.unwrap();
        let count = async |on: &dyn Fn() -> Db| TxRow::query().count().on(&on()).await.unwrap();
        assert_eq!(count(&|| db.clone()).await, 2);
        assert_eq!(TxRow::query().count().on(&db.replica()).await.unwrap(), 2);
        let reading = db.connected_to(Role::Reading);
        assert_eq!(TxRow::query().count().on(&reading).await.unwrap(), 2);
        db.scope(async {
            let seen = loco_orm::Current::db().unwrap();
            assert_eq!(TxRow::query().count().on(&seen).await.unwrap(), 2);
        })
        .await;
        db.transaction(async |_| {
            let seen = loco_orm::Current::db().unwrap();
            assert!(seen.is_pinned());
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
        let locked = TxRow::query().filter(TxRow::title.eq("a")).first();
        let row = locked.on(db).await.unwrap().unwrap();
        db.with_lock(&row, TxOptions::new(), async |tx, _| {
            TxRow::new()
                .set(TxRow::title, "locked")
                .create()
                .on(tx)
                .await
                .map(drop)
        })
        .await
        .unwrap();
        assert_eq!(titles(db).await, ["kept", "a", "locked"]);

        // What needs a second connection is refused.
        assert!(db.acquire().await.is_err());
        let pool = db.connection_pool();
        assert!(pool.checkout().await.is_err());
        assert!(pool.lease_connection().await.is_err());
        assert!(pool.with_connection(async |_| ()).await.is_err());
        assert!(!db.supports_concurrent_connections());
    })
    .await;
}

/// Once the test is over its handles are dead: they do not fall back to the pool.
#[tokio::test]
async fn nothing_is_written_after_the_end() {
    each("ptx_ended", async |db, _| {
        let left = db.clone();
        let tx = left.begin().await.unwrap();
        db.__end_pin();
        assert!(TxRow::new()
            .set(TxRow::title, "late")
            .create()
            .on(&tx)
            .await
            .is_err());
        assert!(tx.commit().await.is_err());
        assert!(add(&left, "late").await.is_err());
        assert!(left.begin().await.is_err());
        assert!(left.acquire().await.is_err());
        assert!(left.replica().clone().dialect() == left.dialect());
        assert!(TxRow::query().count().on(&left.replica()).await.is_err());
        assert!(left
            .transaction(async |_| create("late").await)
            .await
            .is_err());
    })
    .await;
}

/// The end of a test while another task's statement or transaction is under way.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ending_during_a_statement_commits_nothing() {
    for round in 0..10 {
        each(&format!("ptx_race{round}"), async |db, _| {
            let tasks: Vec<_> = (0..4)
                .map(|n| {
                    let db = db.clone();
                    tokio::spawn(async move {
                        for i in 0.. {
                            if add(&db, &format!("{n}-{i}")).await.is_err() {
                                return;
                            }
                        }
                    })
                })
                .collect();
            tokio::time::sleep(Duration::from_millis(3)).await;
            db.__end_pin();
            for task in tasks {
                task.await.unwrap();
            }
        })
        .await;
    }
}

#[tokio::test]
async fn options_of_a_transaction() {
    each("ptx_options", async |db, _| {
        if db.dialect() == Dialect::Sqlite {
            return;
        }
        // Checked, then without effect: the connection's transaction is already open (Rails).
        let options = || TxOptions::new().isolation(loco_orm::Isolation::Serializable);
        db.transaction_with(options(), async |_| create("a").await)
            .await
            .unwrap();
        let timeout = async || {
            let (value,) = raw::query::<(String,)>("SHOW lock_timeout")
                .one()
                .on(db)
                .await
                .unwrap();
            value
        };
        let before = timeout().await;
        let read_only = db
            .transaction_with(TxOptions::new().read_only(), async |_| create("b").await)
            .await;
        assert!(read_only.is_err());
        db.transaction_with(
            TxOptions::new().lock_timeout(Duration::from_secs(3)),
            async |_| create("c").await,
        )
        .await
        .unwrap();
        assert_eq!(timeout().await, before, "it ends with the transaction");
        assert_eq!(titles(db).await, ["kept", "a", "c"]);
    })
    .await;
}
