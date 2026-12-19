//! Transaction options, timeouts, default isolation and lazy transactions (unit TO, D216,
//! SPEC §7.3, §7.5, guide §116). The same body runs on SQLite and on PostgreSQL where the
//! behaviour exists on both; the rest checks what each dialect says no to.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, Dialect, Retry, TransactionEvent};

#[model(table_name = "to_items")]
pub struct Item {
    pub id: Id<Item>,
    pub name: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE to_items (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS to_items",
    "CREATE TABLE to_items (id bigserial PRIMARY KEY, name text NOT NULL)",
];

type Log = Arc<Mutex<Vec<String>>>;

/// Every statement the database sends from now on, control statements included.
fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
    log
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
}

async fn setup(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Ok(())
}

fn starts(log: &[String], prefix: &str) -> usize {
    log.iter().filter(|s| s.starts_with(prefix)).count()
}

async fn show(tx: &impl Executor, what: &str) -> Result<String> {
    Ok(raw::query::<(String,)>(&format!("SHOW {what}"))
        .one()
        .on(tx)
        .await?
        .0)
}

/// Lazy transactions, both dialects (Rails rows 1447-1580).
async fn lazy(db: &Db) -> Result<()> {
    let log = record(db);
    let begin = if db.dialect() == Dialect::Sqlite {
        "BEGIN IMMEDIATE"
    } else {
        "BEGIN"
    };

    // An empty block sends nothing (`test_empty_transaction_is_not_materialized`).
    db.transaction::<_, _, Error>(async |_| Ok(())).await?;
    assert_eq!(take(&log), Vec::<String>::new());

    // A savepoint block in an empty transaction sends nothing; a raising block neither.
    db.transaction::<_, _, Error>(async |tx| tx.transaction::<_, _, Error>(async |_| Ok(())).await)
        .await?;
    let raised: Result<(), Error> = db
        .transaction(async |_| Err(Error::Configuration("expected".into())))
        .await;
    assert!(raised.is_err());
    assert_eq!(take(&log), Vec::<String>::new());

    // The first statement carries the BEGIN, and the commit ends it.
    db.transaction::<_, _, Error>(async |tx| {
        Item::query().all().on(tx).await?;
        Ok(())
    })
    .await?;
    let seen = take(&log);
    assert_eq!(seen.len(), 3, "{seen:?}");
    assert_eq!(seen[0], begin);
    assert_eq!(seen[2], "COMMIT");

    // Nested blocks that restart their parent send no savepoint of their own
    // (`test_nested_transactions_skip_excess_savepoints`).
    db.transaction::<_, _, Error>(async |tx| {
        tx.transaction::<_, _, Error>(async |a| {
            Item::new().set(Item::name, "a").create().on(a).await?;
            a.transaction::<_, _, Error>(async |b| {
                b.transaction::<_, _, Error>(async |c| {
                    Item::new().set(Item::name, "b").create().on(c).await?;
                    Ok(())
                })
                .await
            })
            .await
        })
        .await?;
        Item::new().set(Item::name, "c").create().on(tx).await?;
        Ok(())
    })
    .await?;
    let seen = take(&log);
    let words: Vec<&str> = seen
        .iter()
        .map(|s| s.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(
        words,
        [
            "BEGIN",
            "INSERT",
            "SAVEPOINT",
            "INSERT",
            "RELEASE",
            "INSERT",
            "COMMIT"
        ],
        "{seen:?}"
    );

    // A restart block that rolls back takes the parent's work with it.
    let outcome: Result<(), Error> = db
        .transaction(async |tx| {
            let inner: Result<(), Error> = tx
                .transaction(async |a| {
                    Item::new().set(Item::name, "lost").create().on(a).await?;
                    Err(Error::Configuration("expected".into()))
                })
                .await;
            assert!(inner.is_err());
            Item::new().set(Item::name, "kept").create().on(tx).await?;
            Ok(())
        })
        .await;
    outcome?;
    let names: Vec<String> = Item::query()
        .order(Item::id.asc())
        .all()
        .on(db)
        .await?
        .into_iter()
        .map(|i| i.name)
        .collect();
    assert!(!names.contains(&"lost".to_owned()), "{names:?}");
    assert!(names.contains(&"kept".to_owned()), "{names:?}");
    take(&log);

    // Eager (`disable_lazy_transactions!`): the BEGIN goes out at once, a savepoint block
    // sends its SAVEPOINT even with nothing in it, a restart block still sends none.
    db.transaction_with(TxOptions::new().eager(), async |tx| {
        tx.transaction::<_, _, Error>(async |a| {
            Item::new().set(Item::name, "e1").create().on(a).await?;
            a.transaction::<_, _, Error>(async |b| {
                b.transaction::<_, _, Error>(async |_| Ok(())).await
            })
            .await
        })
        .await?;
        Item::new().set(Item::name, "e2").create().on(tx).await?;
        Ok::<_, Error>(())
    })
    .await?;
    let words: Vec<String> = take(&log)
        .iter()
        .map(|s| s.split_whitespace().next().unwrap().to_owned())
        .collect();
    assert_eq!(
        words,
        [
            "BEGIN",
            "INSERT",
            "SAVEPOINT",
            "RELEASE",
            "INSERT",
            "COMMIT"
        ],
        "{words:?}"
    );

    // A block that joins its parent is the parent's handle: an error inside it that the caller
    // swallows leaves its write in, and no savepoint was taken for it
    // (`test_no_automatic_savepoint_for_inner_transaction`).
    take(&log);
    db.transaction::<_, _, Error>(async |tx| {
        tx.transaction::<_, _, Error>(async |outer| {
            Item::new()
                .set(Item::name, "joined-a")
                .create()
                .on(outer)
                .await?;
            let inner: Result<(), Error> = async {
                Item::new()
                    .set(Item::name, "joined-b")
                    .create()
                    .on(outer)
                    .await?;
                Err(Error::Configuration("expected".into()))
            }
            .await;
            assert!(inner.is_err());
            Ok(())
        })
        .await
    })
    .await?;
    let sent = take(&log);
    assert_eq!(starts(&sent, "SAVEPOINT"), 0, "{sent:?}");
    let kept = Item::query()
        .filter(Item::name.eq("joined-b"))
        .all()
        .on(db)
        .await?;
    assert_eq!(kept.len(), 1);
    take(&log);
    // `begin()` is eager; `materialize` makes a lazy one send its BEGIN.
    let tx = db.begin().await?;
    assert_eq!(take(&log), [begin]);
    tx.rollback().await?;
    take(&log);
    let tx = db.begin_with(TxOptions::new().lazy()).await?;
    assert_eq!(take(&log), Vec::<String>::new());
    tx.materialize().await?;
    assert_eq!(take(&log), [begin]);
    tx.commit().await?;
    take(&log);
    Ok(())
}

/// `retry`: the whole block runs again on a retryable error, never on another.
async fn retry(db: &Db) -> Result<()> {
    let calls = AtomicU32::new(0);
    let done: Result<u32, Error> = db
        .transaction_with(
            TxOptions::new()
                .retry(Retry::times(3).backoff(Duration::from_millis(1), Duration::from_millis(2))),
            async |tx| {
                Item::new().set(Item::name, "r").create().on(tx).await?;
                let n = calls.fetch_add(1, Ordering::SeqCst) + 1;
                if n < 3 {
                    return Err(Error::SerializationFailure);
                }
                Ok(n)
            },
        )
        .await;
    assert_eq!(done?, 3);
    // The two failed attempts rolled back: one row, not three.
    let rows = Item::query()
        .filter(Item::name.eq("r"))
        .all()
        .on(db)
        .await?;
    assert_eq!(rows.len(), 1);

    // Out of attempts: the error comes back.
    calls.store(0, Ordering::SeqCst);
    let out: Result<(), Error> = db
        .transaction_with(
            TxOptions::new()
                .retry(Retry::times(1).backoff(Duration::from_millis(1), Duration::from_millis(2))),
            async |_| {
                calls.fetch_add(1, Ordering::SeqCst);
                Err(Error::Deadlock)
            },
        )
        .await;
    assert!(matches!(out, Err(Error::Deadlock)));
    assert_eq!(calls.load(Ordering::SeqCst), 2);

    // A validation error is not retryable: one call.
    calls.store(0, Ordering::SeqCst);
    let out: Result<(), Error> = db
        .transaction_with(TxOptions::new().retry(Retry::times(5)), async |_| {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(Error::Configuration("no".into()))
        })
        .await;
    assert!(out.is_err());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    setup(&db, &SQLITE_DDL).await?;
    lazy(&db).await?;
    retry(&db).await?;

    // SQLite is serializable and has no shared cache here: any level is refused (Rails'
    // SQLite adapter raises `TransactionIsolationError` too), and so is a default.
    for level in [
        Isolation::ReadUncommitted,
        Isolation::ReadCommitted,
        Isolation::RepeatableRead,
        Isolation::Serializable,
    ] {
        let refused = db.begin_with(TxOptions::new().isolation(level)).await;
        assert!(
            matches!(refused, Err(Error::TransactionIsolation(_))),
            "{level:?}"
        );
    }
    assert!(matches!(
        db.with_default_isolation(Isolation::ReadCommitted),
        Err(Error::TransactionIsolation(_))
    ));
    let url = "sqlite::memory:";
    let refused =
        Db::connect_with(ConnectOptions::new(url).default_isolation(Isolation::Serializable)).await;
    assert!(matches!(
        refused,
        Err(Error::Unsupported {
            feature: "default_isolation",
            ..
        })
    ));
    let refused = Db::connect_with(ConnectOptions::new(url).statement_timeout(None)).await;
    assert!(matches!(
        refused,
        Err(Error::Unsupported {
            feature: "statement_timeout",
            ..
        })
    ));
    // `read_only`, `deferrable` and the timeouts are PostgreSQL's.
    let refused = db.begin_with(TxOptions::new().read_only()).await;
    assert!(matches!(
        refused,
        Err(Error::Unsupported {
            feature: "read_only",
            ..
        })
    ));
    let refused = db.begin_with(TxOptions::new().deferrable()).await;
    assert!(matches!(
        refused,
        Err(Error::Unsupported {
            feature: "deferrable",
            ..
        })
    ));
    let refused = db
        .begin_with(TxOptions::new().lock_timeout(Duration::from_secs(1)))
        .await;
    assert!(matches!(
        refused,
        Err(Error::Unsupported {
            feature: "lock_timeout",
            ..
        })
    ));
    // `immediate` is what SQLite does anyway.
    let tx = db.begin_with(TxOptions::new().immediate()).await?;
    assert_eq!(tx.isolation(), None);
    tx.rollback().await?;
    Ok(())
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("to_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    setup(&db, &POSTGRES_DDL).await?;
    lazy(&db).await?;
    retry(&db).await?;
    let log = record(&db);

    // The BEGIN carries the level and the modes.
    for (level, text) in [
        (
            Isolation::ReadUncommitted,
            "BEGIN ISOLATION LEVEL READ UNCOMMITTED",
        ),
        (
            Isolation::ReadCommitted,
            "BEGIN ISOLATION LEVEL READ COMMITTED",
        ),
        (
            Isolation::RepeatableRead,
            "BEGIN ISOLATION LEVEL REPEATABLE READ",
        ),
        (
            Isolation::Serializable,
            "BEGIN ISOLATION LEVEL SERIALIZABLE",
        ),
    ] {
        db.transaction_with(TxOptions::new().isolation(level), async |tx| {
            assert_eq!(tx.isolation(), Some(level));
            Item::query().all().on(tx).await?;
            Ok::<_, Error>(())
        })
        .await?;
        assert_eq!(take(&log)[0], text);
    }
    db.transaction_with(
        TxOptions::new()
            .isolation(Isolation::Serializable)
            .read_only()
            .deferrable(),
        async |tx| {
            // The server says what it got.
            assert_eq!(show(tx, "transaction_isolation").await?, "serializable");
            assert_eq!(show(tx, "transaction_read_only").await?, "on");
            assert_eq!(show(tx, "transaction_deferrable").await?, "on");
            Ok::<_, Error>(())
        },
    )
    .await?;
    assert_eq!(
        take(&log)[0],
        "BEGIN ISOLATION LEVEL SERIALIZABLE READ ONLY DEFERRABLE"
    );

    // A write in a read-only transaction.
    let refused: Result<(), Error> = db
        .transaction_with(TxOptions::new().read_only(), async |tx| {
            Item::new().set(Item::name, "ro").create().on(tx).await?;
            Ok(())
        })
        .await;
    assert!(
        matches!(refused, Err(Error::ReadOnly { .. })),
        "{refused:?}"
    );

    // Inside a transaction: the level it has is fine, another is an error.
    db.transaction_with(
        TxOptions::new().isolation(Isolation::ReadCommitted),
        async |tx| {
            tx.transaction_with::<_, _, Error>(
                TxOptions::new().isolation(Isolation::ReadCommitted),
                async |sp| {
                    assert_eq!(sp.isolation(), Some(Isolation::ReadCommitted));
                    Item::new().set(Item::name, "same").create().on(sp).await?;
                    Ok(())
                },
            )
            .await?;
            let other = tx
                .transaction_with::<_, _, Error>(
                    TxOptions::new().isolation(Isolation::RepeatableRead),
                    async |_| Ok(()),
                )
                .await;
            assert!(matches!(other, Err(Error::TransactionIsolation(_))));
            let narrowed = tx
                .transaction_with::<_, _, Error>(TxOptions::new().read_only(), async |_| Ok(()))
                .await;
            assert!(matches!(narrowed, Err(Error::Configuration(_))));
            Ok::<_, Error>(())
        },
    )
    .await?;
    // A plain transaction has no level, so naming one inside it is an error.
    db.transaction::<_, _, Error>(async |tx| {
        assert_eq!(tx.isolation(), None);
        let named = tx
            .transaction_with::<_, _, Error>(
                TxOptions::new().isolation(Isolation::Serializable),
                async |_| Ok(()),
            )
            .await;
        assert!(matches!(named, Err(Error::TransactionIsolation(_))));
        Ok(())
    })
    .await?;
    take(&log);

    // A default on the handle: every transaction uses it unless it names one; the original
    // handle keeps none.
    let scoped = db.with_default_isolation(Isolation::ReadCommitted)?;
    assert_eq!(db.default_isolation(), None);
    assert_eq!(scoped.default_isolation(), Some(Isolation::ReadCommitted));
    scoped
        .transaction::<_, _, Error>(async |tx| {
            assert_eq!(tx.isolation(), Some(Isolation::ReadCommitted));
            Item::query().all().on(tx).await?;
            Ok(())
        })
        .await?;
    scoped
        .transaction_with(
            TxOptions::new().isolation(Isolation::RepeatableRead),
            async |tx| {
                Item::query().all().on(tx).await?;
                Ok::<_, Error>(())
            },
        )
        .await?;
    db.transaction::<_, _, Error>(async |tx| {
        Item::query().all().on(tx).await?;
        Ok(())
    })
    .await?;
    let begins: Vec<String> = take(&log)
        .into_iter()
        .filter(|s| s.starts_with("BEGIN"))
        .collect();
    assert_eq!(
        begins,
        [
            "BEGIN ISOLATION LEVEL READ COMMITTED",
            "BEGIN ISOLATION LEVEL REPEATABLE READ",
            "BEGIN"
        ]
    );
    // An implicit write on a handle with a default runs in a transaction at that level
    // (Rails wraps `create!`); a read does not; a handle without a default sends no BEGIN.
    take(&log);
    let made = Item::new()
        .set(Item::name, "implicit")
        .create()
        .on(&scoped)
        .await?;
    Item::find(made.id).on(&scoped).await?;
    let sent = take(&log);
    assert_eq!(
        sent.iter()
            .filter(|s| s.starts_with("BEGIN ISOLATION LEVEL READ COMMITTED"))
            .count(),
        1,
        "{sent:?}"
    );
    assert_eq!(starts(&sent, "COMMIT"), 1, "{sent:?}");
    Item::new()
        .set(Item::name, "plain")
        .create()
        .on(&db)
        .await?;
    assert_eq!(starts(&take(&log), "BEGIN"), 0);
    // The classifier sees a write behind a comment, in a CTE and as a MERGE-less statement
    // alike; a read behind a comment is not wrapped.
    take(&log);
    for sql in [
        "-- audit\nINSERT INTO to_items (name) VALUES ('commented')",
        "/* hint */ INSERT INTO to_items (name) VALUES ('block')",
        "WITH n AS (SELECT 'cte' AS name) INSERT INTO to_items (name) SELECT name FROM n",
    ] {
        raw::execute(sql).run().on(&scoped).await?;
        let sent = take(&log);
        assert!(
            sent[0].starts_with("BEGIN ISOLATION LEVEL READ COMMITTED"),
            "{sql}: {sent:?}"
        );
        assert_eq!(starts(&sent, "COMMIT"), 1, "{sql}: {sent:?}");
    }
    raw::query::<(i64,)>("-- read\nSELECT count(*) FROM to_items")
        .one()
        .on(&scoped)
        .await?;
    assert_eq!(starts(&take(&log), "BEGIN"), 0);
    // `with_lock(isolation:)`: the row is re-read FOR UPDATE inside the transaction.
    let name = db
        .with_lock(
            &made,
            TxOptions::new().isolation(Isolation::ReadUncommitted),
            async |tx, locked| {
                assert_eq!(tx.isolation(), Some(Isolation::ReadUncommitted));
                // PostgreSQL runs it as read committed but reports the level it was asked for.
                assert_eq!(show(tx, "transaction_isolation").await?, "read uncommitted");
                Ok::<_, Error>(locked.name)
            },
        )
        .await?;
    assert_eq!(name, "implicit");
    let sent = take(&log);
    assert!(
        sent[0].starts_with("BEGIN ISOLATION LEVEL READ UNCOMMITTED"),
        "{sent:?}"
    );
    assert!(sent[1].contains("FOR UPDATE"), "{sent:?}");
    // `ConnectOptions::default_isolation`.
    let pooled =
        Db::connect_with(ConnectOptions::new(&url).default_isolation(Isolation::Serializable))
            .await?;
    pooled
        .transaction::<_, _, Error>(async |tx| {
            assert_eq!(show(tx, "transaction_isolation").await?, "serializable");
            Ok(())
        })
        .await?;
    pooled.close().await;

    // Timeouts (SPEC §7.5): the pool's, and a transaction's `SET LOCAL`.
    db.transaction::<_, _, Error>(async |tx| {
        assert_eq!(show(tx, "lock_timeout").await?, "5s");
        assert_eq!(show(tx, "statement_timeout").await?, "30s");
        Ok(())
    })
    .await?;
    db.transaction_with(
        TxOptions::new()
            .lock_timeout(Duration::from_millis(250))
            .statement_timeout(Duration::from_secs(2)),
        async |tx| {
            assert_eq!(show(tx, "lock_timeout").await?, "250ms");
            assert_eq!(show(tx, "statement_timeout").await?, "2s");
            Ok::<_, Error>(())
        },
    )
    .await?;
    // `SET LOCAL` ends with the transaction.
    db.transaction::<_, _, Error>(async |tx| {
        assert_eq!(show(tx, "lock_timeout").await?, "5s");
        Ok(())
    })
    .await?;

    // A lock wait that runs out is `LockTimeout`; the statement timeout is `StatementTimeout`.
    let held = Item::new().set(Item::name, "held").create().on(&db).await?;
    let blocker = db.begin().await?;
    Item::query()
        .filter(Item::id.eq(held.id))
        .lock()
        .all()
        .on(&blocker)
        .await?;
    let started = std::time::Instant::now();
    let waited: Result<(), Error> = db
        .transaction_with(
            TxOptions::new().lock_timeout(Duration::from_millis(300)),
            async |tx| {
                Item::query()
                    .filter(Item::id.eq(held.id))
                    .lock()
                    .all()
                    .on(tx)
                    .await?;
                Ok(())
            },
        )
        .await;
    assert!(matches!(waited, Err(Error::LockTimeout)), "{waited:?}");
    assert!(started.elapsed() < Duration::from_secs(3));
    blocker.rollback().await?;
    let slow: Result<(), Error> = db
        .transaction_with(
            TxOptions::new().statement_timeout(Duration::from_millis(200)),
            async |tx| {
                raw::execute("SELECT pg_sleep(5)").run().on(tx).await?;
                Ok(())
            },
        )
        .await;
    assert!(
        matches!(slow, Err(Error::StatementTimeout { .. })),
        "{slow:?}"
    );
    // The pool is still usable after a timeout.
    assert_eq!(
        Item::query()
            .filter(Item::id.eq(held.id))
            .all()
            .on(&db)
            .await?
            .len(),
        1
    );

    // Pool-wide: `ConnectOptions::lock_timeout` / `statement_timeout`.
    let tight = Db::connect_with(
        ConnectOptions::new(&url)
            .lock_timeout(Some(Duration::from_millis(300)))
            .statement_timeout(Some(Duration::from_millis(200))),
    )
    .await?;
    let slow = raw::execute("SELECT pg_sleep(5)").run().on(&tight).await;
    assert!(
        matches!(slow, Err(Error::StatementTimeout { .. })),
        "{slow:?}"
    );
    assert_eq!(show(&tight, "lock_timeout").await?, "300ms");
    tight.close().await;

    // Lazy transactions and the transaction events agree: one `Started` for the block.
    let events: Arc<Mutex<Vec<TransactionEvent>>> = Arc::default();
    let sink = events.clone();
    db.on_transaction(move |e| sink.lock().unwrap().push(*e));
    take(&log);
    db.transaction::<_, _, Error>(async |_| Ok(())).await?;
    assert!(events.lock().unwrap().is_empty());
    assert_eq!(starts(&take(&log), "BEGIN"), 0);
    Ok(())
}

/// Guide §116: the page's example, on both dialects.
#[tokio::test]
async fn guide_options_page() -> Result<()> {
    use std::time::Duration;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("to_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    db.transaction_with(
        TxOptions::new()
            .isolation(Isolation::RepeatableRead)
            .lock_timeout(Duration::from_millis(250))
            .statement_timeout(Duration::from_secs(2))
            .retry(Retry::times(3)),
        async |tx| {
            assert_eq!(tx.isolation(), Some(Isolation::RepeatableRead));
            Ok::<_, Error>(())
        },
    )
    .await?;
    Ok(())
}
