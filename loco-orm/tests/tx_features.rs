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

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;

static RAN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
static BOOM: AtomicUsize = AtomicUsize::new(0);

fn ran(what: &'static str) {
    RAN.lock().unwrap().push(what);
}

fn take() -> Vec<&'static str> {
    std::mem::take(&mut *RAN.lock().unwrap())
}

#[model(table = "tx_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

impl Callbacks for Note {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .try_before_commit(|_, _| {
                ran("before_commit");
                if BOOM.load(Ordering::SeqCst) == 1 {
                    return Err(Error::Configuration("before_commit raised".into()));
                }
                Ok(())
            })
            .try_after_commit(|_, _| {
                ran("after_commit raising");
                if BOOM.load(Ordering::SeqCst) == 2 {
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
                if BOOM.load(Ordering::SeqCst) == 3 {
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
    Note::query().count(db).await.unwrap()
}

async fn guide_failing_callbacks(db: &Db) -> Result<()> {
    // A `before_commit` that raises takes the transaction back: the row is not stored.
    BOOM.store(1, Ordering::SeqCst);
    let saved = Note::new().body("one").create(db).await.unwrap_err();
    assert_eq!(message(&saved), "before_commit raised");
    assert_eq!(count(db).await, 0);
    assert_eq!(take(), ["before_commit", "after_rollback"]);

    // An `after_commit` that raises is the error of the write, after the commit: the row
    // is stored, and the callbacks registered after it (they run in reverse) do not run.
    BOOM.store(2, Ordering::SeqCst);
    let saved = Note::new().body("two").create(db).await.unwrap_err();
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
    BOOM.store(3, Ordering::SeqCst);
    take();
    let block = db
        .transaction::<_, _, Error>(async |tx| {
            Note::new().body("three").create(tx).await?;
            tx.set_rollback_only();
            Ok(())
        })
        .await
        .unwrap_err();
    assert_eq!(message(&block), "after_rollback raised");
    assert_eq!(count(db).await, 1);
    let own = db
        .transaction::<_, _, Error>(async |tx| {
            Note::new().body("four").create(tx).await?;
            Err::<(), _>(Error::Configuration("the block's own".into()))
        })
        .await
        .unwrap_err();
    assert_eq!(message(&own), "the block's own");
    take();
    BOOM.store(0, Ordering::SeqCst);
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    guide_failing_callbacks(db).await?;
    // SQLite takes the write lock when a transaction begins (`BEGIN IMMEDIATE`, Rails'
    // default); PostgreSQL's is a plain `BEGIN`.
    let seen = std::sync::Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().trim().to_owned()));
    db.transaction::<_, _, Error>(async |_| Ok(())).await?;
    let first = seen.lock().unwrap()[0].clone();
    match db.dialect() {
        Dialect::Sqlite => assert_eq!(first, "BEGIN IMMEDIATE"),
        _ => assert_eq!(first, "BEGIN"),
    }
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("tx_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
