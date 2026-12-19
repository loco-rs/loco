//! Unit TX (D192): commit and rollback callbacks that can fail, and `BEGIN IMMEDIATE` on
//! SQLite. The behaviour runs against SQLite always and PostgreSQL when `ORM_PG_URL` is
//! set. `docs/guide/querying.md` §94 is `guide_failing_callbacks`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use std::cell::{Cell, RefCell};
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

// A test is one thread (`#[tokio::test]`) and a commit callback runs on the thread that
// commits, so the SQLite and PostgreSQL tests, which run in parallel, do not share these.
thread_local! {
    static RAN: RefCell<Vec<&'static str>> = const { RefCell::new(Vec::new()) };
    static BOOM: Cell<u8> = const { Cell::new(0) };
}

fn ran(what: &'static str) {
    RAN.with(|r| r.borrow_mut().push(what));
}

fn take() -> Vec<&'static str> {
    RAN.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

fn boom() -> u8 {
    BOOM.with(Cell::get)
}

fn set_boom(n: u8) {
    BOOM.with(|b| b.set(n));
}

#[model(table_name = "tx_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

impl Callbacks for Note {
    fn callbacks(chain: &mut Chain<Self>) {
        // ActiveRecord's own order: a later `after_commit` runs first (D2108).
        chain
            .commit_in_reverse_order()
            .try_before_commit(|_, _| {
                ran("before_commit");
                if boom() == 1 {
                    return Err(Error::Configuration("before_commit raised".into()));
                }
                Ok(())
            })
            .try_after_commit(|_, _| {
                ran("after_commit raising");
                if boom() == 2 {
                    return Err(Error::Configuration("after_commit raised".into()));
                }
                Ok(())
            })
            .try_after_commit(|_, _| {
                ran("after_commit second");
                Ok(())
            })
            .try_after_rollback(|_, _| {
                ran("after_rollback");
                if boom() == 3 {
                    return Err(Error::Configuration("after_rollback raised".into()));
                }
                Ok(())
            });
    }
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE tx_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS tx_notes",
    "CREATE TABLE tx_notes (id bigserial PRIMARY KEY, body text NOT NULL)",
];

fn message(error: &Error) -> String {
    match error {
        Error::Configuration(message) => message.clone(),
        other => panic!("unexpected error: {other:?}"),
    }
}

async fn count(db: &Db) -> i64 {
    Note::query().count().on(db).await.unwrap()
}

async fn guide_failing_callbacks(db: &Db) -> Result<()> {
    // A `before_commit` that raises takes the transaction back: the row is not stored.
    set_boom(1);
    let saved = Note::new()
        .set(Note::body, "one")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(message(&saved), "before_commit raised");
    assert_eq!(count(db).await, 0);
    assert_eq!(take(), ["before_commit", "after_rollback"]);

    // An `after_commit` that raises is the error of the write, after the commit: the row
    // is stored, and the callbacks registered after it (they run in reverse) do not run.
    set_boom(2);
    let saved = Note::new()
        .set(Note::body, "two")
        .create()
        .on(db)
        .await
        .unwrap_err();
    assert_eq!(message(&saved), "after_commit raised");
    assert_eq!(count(db).await, 1);
    assert_eq!(
        take(),
        [
            "before_commit",
            "after_commit second",
            "after_commit raising"
        ]
    );

    // An `after_rollback` that raises is the error of the block that rolled back, when the
    // block itself returned `Ok`; a block's own error wins over it.
    set_boom(3);
    take();
    let block = db
        .transaction::<_, _, Error>(async |tx| {
            Note::new().set(Note::body, "three").create().on(tx).await?;
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap_err();
    assert_eq!(message(&block), "after_rollback raised");
    assert_eq!(count(db).await, 1);
    let own = db
        .transaction::<_, _, Error>(async |tx| {
            Note::new().set(Note::body, "four").create().on(tx).await?;
            Err::<(), _>(Error::Configuration("the block's own".into()))
        })
        .await
        .unwrap_err();
    assert_eq!(message(&own), "the block's own");
    take();

    // A rolled-back savepoint's `after_rollback` error has no block to return it from: the
    // transaction that holds the savepoint returns it when it ends.
    let outer = db
        .transaction::<_, _, Error>(async |tx| {
            let inner = tx
                .transaction::<_, (), Error>(async |sp| {
                    Note::new().set(Note::body, "five").create().on(sp).await?;
                    Err(Error::Configuration("the savepoint's own".into()))
                })
                .await
                .unwrap_err();
            assert_eq!(message(&inner), "the savepoint's own");
            Ok(())
        })
        .await
        .unwrap_err();
    assert_eq!(message(&outer), "after_rollback raised");
    assert_eq!(count(db).await, 1);
    take();
    set_boom(0);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_failing_callbacks(db).await?;
    // `Db::after_commit`: nothing is open, so it runs at once.
    let mut called = 0;
    db.after_commit(|| called += 1);
    assert_eq!(called, 1);
    // SQLite takes the write lock when a transaction begins (`BEGIN IMMEDIATE`, Rails'
    // default); PostgreSQL's is a plain `BEGIN`.
    let seen = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().trim().to_owned()));
    // `begin()` sends its `BEGIN` at once (a `transaction` block waits for its first statement).
    db.begin().await?.rollback().await?;
    let first = seen.lock().unwrap()[0].clone();
    match db.dialect() {
        Dialect::Sqlite => assert_eq!(first, "BEGIN IMMEDIATE"),
        _ => assert_eq!(first, "BEGIN"),
    }
    Ok(())
}

/// Every SQLite transaction takes the write lock when it begins, a read-only one included:
/// a writer on a second connection waits for it. A deferred `BEGIN` would let it through.
#[tokio::test]
async fn sqlite_begin_takes_the_write_lock() -> Result<()> {
    let path = scratch::path(format!("tx_features_{}.db", std::process::id()));
    std::fs::remove_file(&path).ok();
    let url = format!("sqlite://{}?mode=rwc", path.display());
    let a = Db::connect(&url).await?;
    let b = Db::connect(&url).await?;
    raw::execute(SQLITE_DDL[0]).run().on(&a).await?;
    let reader = a.begin().await?;
    let waiting = tokio::time::timeout(
        std::time::Duration::from_millis(300),
        raw::execute("INSERT INTO tx_notes (body) VALUES ('from b')")
            .run()
            .on(&b),
    )
    .await;
    assert!(waiting.is_err(), "the writer got through: {waiting:?}");
    reader.rollback().await?;
    raw::execute("INSERT INTO tx_notes (body) VALUES ('from b')")
        .run()
        .on(&b)
        .await?;
    std::fs::remove_file(&path).ok();
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("tx_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
