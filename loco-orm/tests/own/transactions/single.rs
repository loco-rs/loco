//! A create or update that is one statement is sent without `BEGIN` and `COMMIT`, on a model whose
//! other writes need a transaction.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
use std::task::Poll;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{
    raw, CallbackPhase, ConnectOptions, Db, Dialect, Error, Isolation, JournalMode, Retry,
    TxOptions,
};

use super::{count, run, statements, targets, File, Log};

#[model(table_name = "single_shelves")]
#[has_many(single_books: Book, dependent = delete)]
pub struct Shelf {
    pub id: Id<Shelf>,
    #[validate(presence)]
    pub title: String,
    #[column(default)]
    pub size: i32,
}

#[model(table_name = "single_books")]
#[belongs_to(shelf: Shelf)]
pub struct Book {
    pub id: Id<Book>,
}

/// Each database, on a pool of one connection.
async fn shelves(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for options in targets(name).await {
        out.push(shelves_on(options).await);
    }
    out
}

async fn shelves_on(options: ConnectOptions) -> Db {
    let db = Db::connect_with(options.max_connections(1)).await.unwrap();
    let id = match db.dialect() {
        Dialect::Postgres => "BIGSERIAL PRIMARY KEY",
        _ => "INTEGER PRIMARY KEY",
    };
    let shelves = "title TEXT NOT NULL UNIQUE, size INTEGER NOT NULL DEFAULT 3";
    run(
        &db,
        &format!("CREATE TABLE single_shelves (id {id}, {shelves})"),
    )
    .await;
    run(
        &db,
        &format!("CREATE TABLE single_books (id {id}, shelf_id BIGINT NOT NULL)"),
    )
    .await;
    db
}

async fn shelf(title: &str) -> Result<Shelf, Error> {
    Shelf::new().set(Shelf::title, title).create().await
}

/// The first word of each statement.
fn verbs(log: &Log, from: usize) -> Vec<String> {
    log.all()[from..]
        .iter()
        .map(|sql| sql.split_whitespace().next().unwrap_or("").to_owned())
        .collect()
}

/// The `INSERT` is all a create sends, and it answers the row as stored, defaults included. The
/// destroy, which takes the books with it, keeps its transaction.
#[tokio::test]
async fn one_statement_is_all_that_is_sent() {
    for db in shelves("own_tx_single").await {
        let sent = statements(&db);
        let made = db.scope(shelf("a")).await.unwrap();
        assert_eq!(verbs(&sent, 0), ["INSERT"]);
        assert_eq!((made.title.as_str(), made.size), ("a", 3));

        let at = sent.all().len();
        let made = made
            .change()
            .set(Shelf::size, 4)
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(verbs(&sent, at), ["UPDATE"]);

        let at = sent.all().len();
        made.destroy().on(&db).await.unwrap();
        let delete = verbs(&sent, at);
        assert_eq!(delete.first().map(String::as_str), Some("BEGIN"));
        assert_eq!(delete.last().map(String::as_str), Some("COMMIT"));

        // A refused row stores nothing, and the connection serves the next statement.
        db.scope(shelf("b")).await.unwrap();
        let at = sent.all().len();
        assert!(db.scope(shelf("b")).await.is_err());
        assert!(!verbs(&sent, at).iter().any(|verb| verb == "BEGIN"));
        assert_eq!(count(&db, "single_shelves").await, 1);
        db.close().await;
    }
}

/// What waits for the commit still gets its transaction, and runs after it.
#[tokio::test]
async fn a_commit_callback_keeps_the_transaction() {
    for db in shelves("own_tx_single_commit").await {
        let sent = statements(&db);
        let to = sent.clone();
        db.set_callback::<Shelf>(CallbackPhase::AfterCommit, "told", None, move |_, _| {
            to.push("told");
        });
        db.scope(shelf("a")).await.unwrap();
        assert_eq!(verbs(&sent, 0), ["BEGIN", "INSERT", "COMMIT", "told"]);
        db.close().await;
    }
}

/// In an open transaction the row is part of it.
#[tokio::test]
async fn an_open_transaction_takes_the_row_back() {
    for db in shelves("own_tx_single_open").await {
        let sent = statements(&db);
        let undone: Result<(), Error> = db
            .transaction(async |_| {
                shelf("a").await?;
                // The pool by name joins the block too.
                Shelf::new().set(Shelf::title, "b").create().on(&db).await?;
                Err(Error::Deadlock)
            })
            .await;
        assert!(undone.is_err());
        assert_eq!(verbs(&sent, 0), ["BEGIN", "INSERT", "INSERT", "ROLLBACK"]);
        assert_eq!(count(&db, "single_shelves").await, 0);
        db.close().await;
    }
}

/// Makes every write of the shelves wait: PostgreSQL for the lock of the table, SQLite (a file with a
/// rollback journal) for a reader, which a write waits for at its commit.
async fn hold_back(other: &Db) -> loco_orm::Connection {
    let held = other.acquire().await.unwrap();
    let wait_for = match other.dialect() {
        Dialect::Postgres => "LOCK TABLE single_shelves IN SHARE MODE",
        _ => "SELECT count(*) FROM single_shelves",
    };
    for sql in ["BEGIN", wait_for] {
        raw::execute(sql).run().on(&held).await.unwrap();
    }
    held
}

/// Whether the database has a write of the shelves that waits for [`hold_back`].
async fn write_waits(held: &loco_orm::Connection, file: &File) -> bool {
    if held.dialect() != Dialect::Postgres {
        return file.0.join("a.db-journal").exists();
    }
    let sql = "SELECT count(*) FROM pg_locks WHERE NOT granted \
               AND relation = 'single_shelves'::regclass";
    let waiting = raw::query::<(i64,)>(sql).one().on(held).await.unwrap().0;
    waiting > 0
}

/// A caller that goes away leaves a whole row or none, and a connection the next one can use.
#[tokio::test]
async fn a_caller_that_hangs_up_leaves_the_pool_usable() {
    let file = File::new("single-gone");
    let on_file = ConnectOptions::new(file.url()).journal_mode(JournalMode::Delete);
    let servers = targets("own_tx_single_gone").await.into_iter().skip(1);
    for options in std::iter::once(on_file).chain(servers) {
        let other = Db::connect_with(options.clone()).await.unwrap();
        let db = shelves_on(options).await;
        // While it waits for the connection nothing was sent, so nothing is stored.
        let held = db.acquire().await.unwrap();
        let mut waiting = Box::pin(db.scope(shelf("never")));
        std::future::poll_fn(|cx| {
            assert!(waiting.as_mut().poll(cx).is_pending());
            Poll::Ready(())
        })
        .await;
        drop(waiting);
        drop(held);

        let mut gone = 0;
        // Free to finish, a write may be done before its caller goes away. Held back it never is, and the
        // last caller waits until the database has its write.
        for (polls, hold) in (1..8).flat_map(|polls| [(polls, false), (polls, true)]) {
            let held = if hold {
                Some(hold_back(&other).await)
            } else {
                None
            };
            let title = format!("gone {polls} {hold}");
            let mut future = Box::pin(db.scope(shelf(&title)));
            let mut left = polls;
            let mut done = false;
            while !done && left > 0 {
                done = std::future::poll_fn(|cx| Poll::Ready(future.as_mut().poll(cx).is_ready()))
                    .await;
                left -= 1;
                if let Some(held) = held.as_ref().filter(|_| polls == 7) {
                    left = usize::from(!write_waits(held, &file).await);
                }
                tokio::task::yield_now().await;
            }
            assert!(!(hold && done), "a write that is held back was answered");
            drop(future);
            gone += usize::from(!done);
            if let Some(held) = held {
                raw::execute("ROLLBACK").run().on(&held).await.unwrap();
            }
            let title = format!("next {polls} {hold}");
            let next = db.scope(shelf(&title));
            tokio::time::timeout(Duration::from_secs(20), next)
                .await
                .unwrap()
                .unwrap();
        }
        assert!(gone > 0, "no caller went away");
        let titles: Vec<String> = Shelf::query().pluck(Shelf::title).on(&db).await.unwrap();
        assert!(!titles.iter().any(|t| t == "never"), "{titles:?}");
        let next = titles.iter().filter(|t| t.starts_with("next")).count();
        assert_eq!(next, 14, "{titles:?}");
        db.close().await;
        other.close().await;
    }
}

/// A block that runs again stores the row of its last run only.
#[tokio::test]
async fn a_retried_block_stores_the_row_once() {
    for db in shelves("own_tx_single_retry").await {
        let runs = Log::default();
        db.transaction_with(TxOptions::new().retry(Retry::times(3)), async |_| {
            runs.push("run");
            shelf("a").await?;
            if runs.all().len() < 3 {
                return Err(Error::SerializationFailure);
            }
            Ok::<_, Error>(())
        })
        .await
        .unwrap();
        assert_eq!(runs.all().len(), 3);
        assert_eq!(count(&db, "single_shelves").await, 1);
        db.close().await;
    }
}

/// A handle with an isolation level of its own runs the row in a transaction at that level.
#[tokio::test]
async fn a_default_isolation_level_reaches_the_row() {
    for db in shelves("own_tx_single_level").await {
        if db.dialect() == Dialect::Sqlite {
            db.close().await;
            continue;
        }
        let strict = db.with_default_isolation(Isolation::Serializable).unwrap();
        run(
            &db,
            "ALTER TABLE single_shelves ALTER title SET DEFAULT '', ADD level TEXT DEFAULT \
             current_setting('transaction_isolation')",
        )
        .await;
        strict.scope(shelf("a")).await.unwrap();
        db.scope(shelf("b")).await.unwrap();
        let levels =
            loco_orm::raw::query::<(String,)>("SELECT level FROM single_shelves ORDER BY title");
        let levels = levels.all().on(&db).await.unwrap();
        assert_eq!(
            levels,
            [("serializable".to_owned(),), ("read committed".to_owned(),)]
        );
        db.close().await;
    }
}
