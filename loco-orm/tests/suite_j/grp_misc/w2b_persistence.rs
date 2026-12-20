//! W2b: model hooks (halting, rollback on a failed hook, `after_commit` and
//! `after_rollback` ordering, discard on a savepoint rollback). Behaviour on SQLite
//! always and on Postgres when `ORM_PG_URL` is set, and the statement log of an aborted
//! write on both.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::missing_const_for_fn,
    clippy::use_self
)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::Dialect;
use loco_orm::{raw, ConnectOptions};

#[model(table_name = "w2b_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

// guide: hooks
#[model(table_name = "guide_subscribers", callbacks)]
pub struct Subscriber {
    pub id: Id<Subscriber>,
    pub email: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Subscriber {
    // Normalise or reject; `Err` halts the write (Rails `throw :abort`).
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        let Some(email) = new.get(Subscriber::email) else {
            return Ok(());
        };
        if email.trim().is_empty() {
            return Err(Error::aborted::<Self>(Op::Create));
        }
        new.set(Subscriber::email, email.trim().to_lowercase());
        Ok(())
    }

    fn after_commit(&self, op: Op) {
        if matches!(op, Op::Create) {
            println!("subscriber {} created", self.id);
        }
    }
}
// end guide

static EVENTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn note(event: String) {
    EVENTS.lock().unwrap().push(event);
}

fn events() -> Vec<String> {
    std::mem::take(&mut *EVENTS.lock().unwrap())
}

impl Callbacks for Note {
    fn before_create(new: &mut Draft<'_, Self>) -> Result<()> {
        match new.get(Note::title).as_deref() {
            Some("abort") => Err(Error::aborted::<Self>(Op::Create)),
            Some("") => {
                new.set(Note::title, "untitled");
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn before_update(changes: &mut Draft<'_, Self>) -> Result<()> {
        if changes.get(Note::title).as_deref() == Some("abort") {
            return Err(Error::aborted::<Self>(Op::Update));
        }
        Ok(())
    }

    fn before_destroy(&self) -> Result<()> {
        if self.title == "keep" {
            return Err(Error::aborted::<Self>(Op::Delete));
        }
        Ok(())
    }

    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait declares this method async"
    )]
    async fn after_write<E: Executor>(&self, _op: Op, _db: &E) -> Result<()> {
        if self.title == "boom" {
            return Err(Error::RolledBack);
        }
        Ok(())
    }

    fn after_commit(&self, op: Op) {
        note(format!("commit {} {op:?}", self.title));
    }

    fn after_rollback(&self, op: Op) {
        note(format!("rollback {} {op:?}", self.title));
    }
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE w2b_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 3] = [
    "DROP TABLE IF EXISTS w2b_notes",
    "DROP TABLE IF EXISTS guide_subscribers",
    "CREATE TABLE w2b_notes (id bigserial PRIMARY KEY, title text NOT NULL)",
];

type Log = Arc<Mutex<Vec<String>>>;

async fn titles(db: &Db) -> Result<Vec<String>> {
    Note::filter(Note::title.ne(""))
        .order(Note::id)
        .select(Note::title)
        .all()
        .on(db)
        .await
}

async fn halting(db: &Db) -> Result<()> {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));

    // A hook that normalises.
    let blank = db
        .transaction(async |tx| Note::new().set(Note::title, "").create().on(tx).await)
        .await?;
    assert_eq!(blank.title, "untitled");
    events();

    // before_create halts: a typed error, no INSERT.
    log.lock().unwrap().clear();
    let err = db
        .transaction(async |tx| Note::new().set(Note::title, "abort").create().on(tx).await)
        .await
        .expect_err("aborted");
    assert!(
        matches!(
            err,
            Error::Aborted {
                model: "Note",
                operation: Op::Create
            }
        ),
        "{err:?}"
    );
    assert_eq!(err.label(), "aborted");
    assert!(
        !log.lock().unwrap().iter().any(|s| s.starts_with("INSERT")),
        "no INSERT was sent"
    );

    // before_update and before_destroy halt.
    let row = db
        .transaction(async |tx| Note::new().set(Note::title, "keep").create().on(tx).await)
        .await?;
    events();
    let err = db
        .transaction(async |tx| {
            row.clone()
                .change()
                .set(Note::title, "abort")
                .update()
                .on(tx)
                .await
        })
        .await
        .expect_err("update halted");
    assert_eq!(err.label(), "aborted");
    let err = db
        .transaction(async |tx| row.clone().destroy().on(tx).await)
        .await
        .expect_err("delete halted");
    // Rails' `RecordNotDestroyed`: "Failed to destroy Note with id=N" (D1917)
    assert!(
        matches!(err, Error::NotDestroyed { model: "Note", .. }),
        "{err:?}"
    );
    assert_eq!(err.label(), "aborted");
    assert_eq!(titles(db).await?, ["untitled", "keep"]);
    assert_eq!(
        events(),
        Vec::<String>::new(),
        "a halted write runs no callback"
    );

    // Rails `delete` skips the callbacks: the halting before_destroy does not run, and
    // neither does after_commit. Deleting a row that is already gone is Ok.
    let gone = Note::new().set(Note::title, "keep").create().on(db).await?;
    events();
    gone.clone().delete().on(db).await?;
    assert_eq!(titles(db).await?, ["untitled", "keep"]);
    assert_eq!(events(), Vec::<String>::new(), "delete runs no callback");
    gone.delete().on(db).await?;
    Ok(())
}

async fn failing_after_write(db: &Db) -> Result<()> {
    events();
    // An error in after_write fails the call and rolls the transaction back, the INSERT
    // with it; after_rollback runs for the earlier write of the same transaction too.
    let err = db
        .transaction(async |tx| {
            Note::new()
                .set(Note::title, "first")
                .create()
                .on(tx)
                .await?;
            Note::new().set(Note::title, "boom").create().on(tx).await?;
            Ok(())
        })
        .await
        .expect_err("after_write failed");
    assert!(matches!(err, Error::RolledBack), "{err:?}");
    assert_eq!(titles(db).await?, ["untitled", "keep"]);
    assert_eq!(
        events(),
        ["rollback first Create", "rollback boom Create"],
        "both writes were undone, in order"
    );
    Ok(())
}

async fn ordering(db: &Db) -> Result<()> {
    events();
    // after_commit runs after COMMIT, in write order, once per record (D252 round 3): the
    // create and the update of `a` merge into one Create carrying the last write's state.
    db.transaction(async |tx| {
        let a = Note::new().set(Note::title, "a").create().on(tx).await?;
        note("body".into());
        a.change().set(Note::title, "a2").update().on(tx).await?;
        Note::new().set(Note::title, "b").create().on(tx).await?;
        Ok(())
    })
    .await?;
    assert_eq!(events(), ["body", "commit a2 Create", "commit b Create"]);

    // An explicit rollback runs after_rollback, never after_commit.
    let tx = db.begin().await?;
    Note::new()
        .set(Note::title, "gone")
        .create()
        .on(&tx)
        .await?;
    tx.rollback().await?;
    assert_eq!(events(), ["rollback gone Create"]);

    // A savepoint that rolls back discards its writes' commit callbacks (they become
    // rollback callbacks, run at once); the outer writes keep theirs.
    db.transaction(async |tx| {
        Note::new()
            .set(Note::title, "outer")
            .create()
            .on(tx)
            .await?;
        let sp = tx.begin_savepoint().await?;
        Note::new()
            .set(Note::title, "inner")
            .create()
            .on(&sp)
            .await?;
        sp.rollback().await?;
        assert_eq!(events(), ["rollback inner Create"]);
        Ok(())
    })
    .await?;
    assert_eq!(events(), ["commit outer Create"]);

    // A savepoint that commits keeps them.
    db.transaction(async |tx| {
        let sp = tx.begin_savepoint().await?;
        Note::new()
            .set(Note::title, "kept")
            .create()
            .on(&sp)
            .await?;
        sp.commit().await?;
        Ok(())
    })
    .await?;
    assert_eq!(events(), ["commit kept Create"]);
    assert!(titles(db).await?.contains(&"kept".to_owned()));
    assert!(!titles(db).await?.contains(&"inner".to_owned()));

    // A delete reports Op::Delete with the deleted row.
    let victim = Note::filter(Note::title.eq("kept"))
        .first()
        .on(db)
        .await?
        .unwrap();
    db.transaction(async |tx| victim.destroy().on(tx).await)
        .await?;
    assert_eq!(events(), ["commit kept Delete"]);
    Ok(())
}

async fn guide_hooks(db: &Db) -> Result<()> {
    // guide: hooks-run
    // On the pool the write opens a transaction of its own (Rails wraps every save), runs
    // the hooks inside it and commits; `after_commit` runs then. Inside
    // `db.transaction(..)` the write joins that transaction instead.
    let subscriber = Subscriber::new()
        .set(Subscriber::email, "  Ann@Example.test ")
        .create()
        .on(db)
        .await?;
    assert_eq!(subscriber.email, "ann@example.test");
    // end guide
    let blank = db
        .transaction(async |tx| {
            Subscriber::new()
                .set(Subscriber::email, "  ")
                .create()
                .on(tx)
                .await
        })
        .await;
    assert_eq!(blank.expect_err("halted").label(), "aborted");
    Ok(())
}

fn subscribers_ddl(db: &Db) -> &'static str {
    match db.dialect() {
        Dialect::Sqlite => {
            "CREATE TABLE guide_subscribers (id INTEGER PRIMARY KEY AUTOINCREMENT, \
             email TEXT NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)"
        }
        _ => {
            "CREATE TABLE guide_subscribers (id bigserial PRIMARY KEY, email text NOT NULL, \
             created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)"
        }
    }
}

async fn named_savepoints(db: &Db) -> Result<()> {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        let sql = e.sql();
        if ["SAVEPOINT", "ROLLBACK TO", "RELEASE"]
            .iter()
            .any(|verb| sql.starts_with(verb))
        {
            sink.lock().unwrap().push(sql.to_owned());
        }
    });
    events();

    // guide: savepoints
    let kept = db
        .transaction(async |tx| {
            Note::new().set(Note::title, "one").create().on(tx).await?;
            let first = tx.savepoint("first").await?;
            Note::new()
                .set(Note::title, "two")
                .create()
                .on(&first)
                .await?;
            first.rollback_to().await?; // "two" is gone, the savepoint is still open
            Note::new()
                .set(Note::title, "three")
                .create()
                .on(&first)
                .await?;
            first.release().await?; // "three" stays, in the transaction
            Note::filter(Note::title.ne(""))
                .order(Note::id)
                .select(Note::title)
                .all()
                .on(tx)
                .await
        })
        .await?;
    // end guide
    assert!(
        kept.ends_with(&["one".to_owned(), "three".to_owned()]),
        "{kept:?}"
    );
    assert!(!kept.contains(&"two".to_owned()));
    assert_eq!(
        std::mem::take(&mut *log.lock().unwrap()),
        [
            "SAVEPOINT first",
            "ROLLBACK TO SAVEPOINT first",
            "RELEASE SAVEPOINT first"
        ]
    );
    // Rails' raw `rollback_to_savepoint` is invisible to the transaction manager (D1836): "two" still
    // commits and does not roll back. SQLite gives its id to "three", and records of one class and id
    // are folded into one commit; PostgreSQL does not reuse it.
    let expected: &[&str] = if db.dialect() == loco_orm::Dialect::Sqlite {
        &["commit one Create", "commit three Create"]
    } else {
        &[
            "commit one Create",
            "commit two Create",
            "commit three Create",
        ]
    };
    assert_eq!(events(), expected);

    // A named savepoint nests in another, and the bad names are refused before any SQL.
    db.transaction(async |tx| {
        let outer = tx.savepoint("outer_1").await?;
        let inner = outer.savepoint("inner_1").await?;
        inner.release().await?;
        outer.release().await?;
        for bad in ["", "1st", "a b", "x;DROP TABLE t", "loco_sp_9"] {
            let refused = tx.savepoint(bad).await.err();
            assert!(matches!(refused, Some(Error::Configuration(_))), "{bad}");
        }
        Ok(())
    })
    .await?;
    assert_eq!(
        std::mem::take(&mut *log.lock().unwrap()),
        [
            "SAVEPOINT outer_1",
            "SAVEPOINT inner_1",
            "RELEASE SAVEPOINT inner_1",
            "RELEASE SAVEPOINT outer_1"
        ]
    );
    events();
    Ok(())
}

/// D87: a hooked write on the pool opens its own transaction and commits it.
async fn on_the_pool(db: &Db) -> Result<()> {
    events();
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));

    let made = Note::new()
        .set(Note::title, "pooled")
        .create()
        .on(db)
        .await?;
    assert_eq!(
        events(),
        ["commit pooled Create"],
        "after_commit ran on commit"
    );
    let sql = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(sql.len(), 3, "BEGIN, INSERT, COMMIT: {sql:?}");
    assert!(
        sql[0].starts_with("BEGIN") && sql[2].starts_with("COMMIT"),
        "{sql:?}"
    );

    let renamed = made
        .change()
        .set(Note::title, "renamed")
        .update()
        .on(db)
        .await?;
    assert_eq!(events(), ["commit renamed Update"]);
    renamed.destroy().on(db).await?;
    assert_eq!(events(), ["commit renamed Delete"]);

    // A failing hook takes the pool's own transaction back, the INSERT with it.
    let err = Note::new()
        .set(Note::title, "boom")
        .create()
        .on(db)
        .await
        .expect_err("after_write failed");
    assert!(matches!(err, Error::RolledBack), "{err:?}");
    assert_eq!(events(), ["rollback boom Create"]);
    assert!(!titles(db).await?.contains(&"boom".to_owned()));

    // A halted write sends nothing, not even a BEGIN that matters.
    let err = Note::new()
        .set(Note::title, "abort")
        .create()
        .on(db)
        .await
        .expect_err("halted");
    assert_eq!(err.label(), "aborted");
    assert!(events().is_empty());
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    raw::execute(subscribers_ddl(db)).run().on(db).await?;
    guide_hooks(db).await?;
    halting(db).await?;
    failing_after_write(db).await?;
    ordering(db).await?;
    named_savepoints(db).await?;
    on_the_pool(db).await
}

#[tokio::test]
async fn hooks_on_both_dialects() -> Result<()> {
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:")).await?;
    every_check(&db, &SQLITE_DDL).await?;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("w2b_persistence: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect_with(ConnectOptions::new(url)).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE w2b_notes").run().on(&db).await?;
    raw::execute("DROP TABLE guide_subscribers")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
