//! W2a: upsert, optimistic locking, touch and timestamp columns under other names.
//! SQL snapshots for SQLite and Postgres (the statements the database saw), and the
//! same behaviour run on SQLite always and Postgres when `ORM_PG_URL` is set. The
//! examples of `docs/guide/basics.md` are the `guide_*` functions, verbatim.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::missing_const_for_fn
)]

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use loco_orm::exec::Clock;
use loco_orm::prelude::*;
use loco_orm::Dialect;
use loco_orm::{excluded, raw, ConnectOptions};

#[model(table_name = "w2_books")]
pub struct Book {
    pub id: Id<Book>,
    pub isbn: String,
    pub title: String,
    pub pages: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "w2_docs")]
pub struct Doc {
    pub id: Id<Doc>,
    pub name: String,
    pub hits: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "w2_legacy")]
pub struct Legacy {
    pub id: Id<Legacy>,
    pub name: String,
    #[timestamp(created)]
    pub created_on: Timestamp,
    #[timestamp(updated)]
    pub changed_on: Timestamp,
    pub read_at: Option<Timestamp>,
}

#[model(table_name = "w2_plain")]
pub struct Plain {
    pub id: Id<Plain>,
    pub name: String,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE w2_books (id INTEGER PRIMARY KEY AUTOINCREMENT, isbn TEXT NOT NULL UNIQUE, \
     title TEXT NOT NULL, pages INTEGER NOT NULL, created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE w2_docs (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
     hits INTEGER NOT NULL DEFAULT 0, lock_version INTEGER NOT NULL DEFAULT 0, \
     created_at TEXT NOT NULL, updated_at TEXT NOT NULL)",
    "CREATE TABLE w2_legacy (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, \
     created_on TEXT NOT NULL, changed_on TEXT NOT NULL, read_at TEXT)",
    "CREATE TABLE w2_plain (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
    "DROP TABLE IF EXISTS w2_books",
    "DROP TABLE IF EXISTS w2_docs",
    "DROP TABLE IF EXISTS w2_legacy",
    "DROP TABLE IF EXISTS w2_plain",
    "CREATE TABLE w2_books (id bigserial PRIMARY KEY, isbn text NOT NULL UNIQUE, \
     title text NOT NULL, pages integer NOT NULL, created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
    "CREATE TABLE w2_docs (id bigserial PRIMARY KEY, name text NOT NULL, \
     hits integer NOT NULL DEFAULT 0, lock_version integer NOT NULL DEFAULT 0, \
     created_at timestamptz NOT NULL, updated_at timestamptz NOT NULL)",
    "CREATE TABLE w2_legacy (id bigserial PRIMARY KEY, name text NOT NULL, \
     created_on timestamptz NOT NULL, changed_on timestamptz NOT NULL, read_at timestamptz)",
    "CREATE TABLE w2_plain (id bigserial PRIMARY KEY, name text NOT NULL)",
];

/// A clock the test moves.
#[derive(Clone, Default)]
struct Tick(Arc<AtomicI64>);

impl Tick {
    fn set(&self, seconds: i64) {
        self.0.store(seconds, Ordering::SeqCst);
    }
}

impl Clock for Tick {
    fn now(&self) -> Timestamp {
        Timestamp::from_timestamp(1_700_000_000 + self.0.load(Ordering::SeqCst), 0).unwrap()
    }
}

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_timestamp(1_700_000_000 + seconds, 0).unwrap()
}

type Log = Arc<Mutex<Vec<String>>>;

fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| sink.lock().unwrap().push(e.sql().to_owned()));
    log
}

/// The statements since the last call that start with `verb`.
fn seen(log: &Log, verb: &str) -> Vec<String> {
    std::mem::take(&mut *log.lock().unwrap())
        .into_iter()
        .filter(|s| s.starts_with(verb))
        .collect()
}

#[track_caller]
fn snap(log: &Log, db: &Db, verb: &str, sqlite: &str, postgres: &str) {
    let got = seen(log, verb);
    let want = match db.dialect() {
        Dialect::Sqlite => sqlite,
        Dialect::Postgres => postgres,
        other => panic!("{other:?}"),
    };
    assert_eq!(got, [want], "{:?}", db.dialect());
}

fn book(isbn: &str, title: &str, pages: i32) -> loco_orm::Build<Book> {
    Book::new()
        .set(Book::isbn, isbn)
        .set(Book::title, title)
        .set(Book::pages, pages)
}

async fn upserts(db: &Db, clock: &Tick) -> Result<()> {
    let log = record(db);

    // New row: inserted, both timestamps are the clock.
    clock.set(0);
    let first = Book::upsert(book("111", "Dune", 400))
        .on_conflict(Book::isbn)
        .update_all_columns()
        .returning()
        .on(db)
        .await?
        .unwrap();
    assert_eq!((first.title.as_str(), first.pages), ("Dune", 400));
    assert_eq!((first.created_at, first.updated_at), (at(0), at(0)));
    snap(
        &log,
        db,
        "INSERT",
        r#"INSERT INTO "w2_books" ("isbn", "title", "pages", "created_at", "updated_at") VALUES (?, ?, ?, ?, ?) ON CONFLICT ("isbn") DO UPDATE SET "title" = "excluded"."title", "pages" = "excluded"."pages", "updated_at" = (CASE WHEN ("w2_books"."title" IS "excluded"."title" AND "w2_books"."pages" IS "excluded"."pages") THEN "w2_books"."updated_at" ELSE ? END) RETURNING "id", "isbn", "title", "pages", "created_at", "updated_at""#,
        r#"INSERT INTO "w2_books" ("isbn", "title", "pages", "created_at", "updated_at") VALUES ($1, $2, $3, $4, $5) ON CONFLICT ("isbn") DO UPDATE SET "title" = "excluded"."title", "pages" = "excluded"."pages", "updated_at" = (CASE WHEN (("w2_books"."title" IS NOT DISTINCT FROM "excluded"."title") AND ("w2_books"."pages" IS NOT DISTINCT FROM "excluded"."pages")) THEN "w2_books"."updated_at" ELSE $6 END) RETURNING "id", "isbn", "title", "pages", "created_at", "updated_at""#,
    );

    // Conflict with other values: the row is updated in place, updated_at moves,
    // created_at stays.
    clock.set(10);
    let second = Book::upsert(book("111", "Dune (2nd ed.)", 412))
        .on_conflict(Book::isbn)
        .update_all_columns()
        .returning()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(second.id, first.id);
    assert_eq!(
        (second.title.as_str(), second.pages),
        ("Dune (2nd ed.)", 412)
    );
    assert_eq!((second.created_at, second.updated_at), (at(0), at(10)));

    // Conflict with the same values: nothing changes, updated_at stays.
    clock.set(20);
    let same = Book::upsert(book("111", "Dune (2nd ed.)", 412))
        .on_conflict(Book::isbn)
        .update_all_columns()
        .returning()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(same.updated_at, at(10));

    // `update` names the columns a conflict writes; the others keep their values.
    clock.set(30);
    let named = Book::upsert(book("111", "Dune Messiah", 1))
        .on_conflict(Book::isbn)
        .update(Book::title)
        .returning()
        .on(db)
        .await?
        .unwrap();
    assert_eq!((named.title.as_str(), named.pages), ("Dune Messiah", 412));
    assert_eq!(named.updated_at, at(30));

    // `set` computes from the stored and the proposed value.
    let summed = Book::upsert(book("111", "ignored", 8))
        .on_conflict(Book::isbn)
        .set(Book::pages, Book::pages + excluded(Book::pages))
        .returning()
        .on(db)
        .await?
        .unwrap();
    assert_eq!((summed.title.as_str(), summed.pages), ("Dune Messiah", 420));

    // `ignore` keeps the stored row and returns nothing.
    let skipped = Book::upsert(book("111", "other", 1))
        .on_conflict(Book::isbn)
        .ignore()
        .returning()
        .on(db)
        .await?;
    assert!(skipped.is_none());
    let _ = seen(&log, "INSERT");
    let fresh = Book::upsert(book("222", "Emma", 300))
        .on_conflict(Book::isbn)
        .ignore()
        .run()
        .on(db)
        .await?;
    assert_eq!(fresh, 1);
    snap(
        &log,
        db,
        "INSERT",
        r#"INSERT INTO "w2_books" ("isbn", "title", "pages", "created_at", "updated_at") VALUES (?, ?, ?, ?, ?) ON CONFLICT ("isbn") DO NOTHING"#,
        r#"INSERT INTO "w2_books" ("isbn", "title", "pages", "created_at", "updated_at") VALUES ($1, $2, $3, $4, $5) ON CONFLICT ("isbn") DO NOTHING"#,
    );

    // `filter`: only update when the proposed row is a larger edition.
    let kept = Book::upsert(book("222", "Emma (short)", 100))
        .on_conflict(Book::isbn)
        .update_all_columns()
        .filter(Book::pages.lt(excluded(Book::pages)))
        .returning()
        .on(db)
        .await?;
    assert!(kept.is_none());
    let grown = Book::upsert(book("222", "Emma (long)", 500))
        .on_conflict(Book::isbn)
        .update_all_columns()
        .filter(Book::pages.lt(excluded(Book::pages)))
        .returning()
        .on(db)
        .await?
        .unwrap();
    assert_eq!((grown.title.as_str(), grown.pages), ("Emma (long)", 500));

    // Many rows: the last of equal targets wins; the rest are inserted or updated.
    clock.set(40);
    let many = db
        .transaction(async |tx| {
            Book::upsert_all([
                book("111", "A", 1),
                book("333", "B", 2),
                book("111", "C", 3),
                book("444", "D", 4),
            ])
            .on_conflict(Book::isbn)
            .update_all_columns()
            .returning()
            .on(tx)
            .await
        })
        .await?;
    let got: Vec<(&str, &str, i32)> = many
        .iter()
        .map(|b| (b.isbn.as_str(), b.title.as_str(), b.pages))
        .collect();
    assert_eq!(got, [("333", "B", 2), ("111", "C", 3), ("444", "D", 4)]);
    assert_eq!(Book::count().on(db).await?, 4);

    // No rows, no statement.
    let _ = seen(&log, "INSERT");
    let none = db
        .transaction(async |tx| {
            Book::upsert_all(Vec::<loco_orm::Build<Book>>::new())
                .on_conflict(Book::isbn)
                .update_all_columns()
                .run()
                .on(tx)
                .await
        })
        .await?;
    assert_eq!((none, seen(&log, "INSERT").len()), (0, 0));

    Ok(())
}

async fn locking(db: &Db, clock: &Tick) -> Result<()> {
    clock.set(0);
    let doc = Doc::new()
        .set(Doc::name, "spec")
        .set(Doc::hits, 0)
        .create()
        .on(db)
        .await?;
    assert_eq!(doc.lock_version, 0);
    let mut other = Doc::find(doc.id).on(db).await?;

    // The write checks and bumps the version. The clock has moved since the create, so the
    // stamp is a change and is written; with the clock still at the create's instant Rails (and
    // Loco since D1885) leave `updated_at` out of the SET, as it is unchanged.
    clock.set(1);
    let log = record(db);
    let first = doc
        .change()
        .set(Doc::name, "spec v2")
        .update()
        .on(db)
        .await?;
    assert_eq!((first.name.as_str(), first.lock_version), ("spec v2", 1));
    snap(
        &log,
        db,
        "UPDATE",
        r#"UPDATE "w2_docs" SET "name" = ?, "updated_at" = ?, "lock_version" = "w2_docs"."lock_version" + ? WHERE "w2_docs"."id" = ? AND "w2_docs"."lock_version" = ?"#,
        r#"UPDATE "w2_docs" SET "name" = $1, "updated_at" = $2, "lock_version" = "w2_docs"."lock_version" + $3 WHERE "w2_docs"."id" = $4 AND "w2_docs"."lock_version" = $5"#,
    );

    // A copy read before is stale: update, touch and delete all say so.
    let stale = other
        .clone()
        .change()
        .set(Doc::name, "lost")
        .update()
        .on(db)
        .await;
    assert!(
        matches!(stale, Err(Error::Stale { model: "Doc", .. })),
        "{stale:?}"
    );
    let touched = other.touch().on(db).await;
    assert!(matches!(touched, Err(Error::Stale { .. })), "{touched:?}");
    let deleted = other.clone().destroy().on(db).await;
    assert!(matches!(deleted, Err(Error::Stale { .. })), "{deleted:?}");
    assert_eq!(Doc::find(first.id).on(db).await?.name, "spec v2");

    // Read again, write again.
    other = Doc::find(first.id).on(db).await?;
    let again = other
        .change()
        .set(Doc::name, "spec v3")
        .update()
        .on(db)
        .await?;
    assert_eq!(again.lock_version, 2);

    // An unchanged changeset sends nothing and keeps the version.
    let kept = again.clone().change().update().on(db).await?;
    assert_eq!(kept.lock_version, 2);

    // touch bumps too.
    clock.set(5);
    let touched = again.touch().on(db).await?;
    assert_eq!((touched.lock_version, touched.updated_at), (3, at(5)));

    // `update_all` moves the version up by one, as Rails' does (D175).
    Doc::filter(Doc::id.eq(first.id))
        .change()
        .set(Doc::hits, Doc::hits + 1)
        .update_all()
        .on(db)
        .await?;
    assert_eq!(Doc::find(first.id).on(db).await?.lock_version, 4);
    Doc::filter(Doc::id.eq(first.id))
        .change()
        .set(Doc::hits, Doc::hits + 1)
        .bump_lock_version()
        .update_all()
        .on(db)
        .await?;
    let now = Doc::find(first.id).on(db).await?;
    assert_eq!((now.hits, now.lock_version), (2, 5));

    // Deleting the current record works; deleting it twice is stale.
    now.clone().destroy().on(db).await?;
    let gone = now.destroy().on(db).await;
    assert!(matches!(gone, Err(Error::Stale { .. })), "{gone:?}");
    Ok(())
}

async fn touching(db: &Db, clock: &Tick) -> Result<()> {
    // A model without timestamps: touch is a no-op and sends nothing.
    let plain = Plain::new().set(Plain::name, "p").create().on(db).await?;
    let log = record(db);
    let same = plain.touch().on(db).await?;
    assert_eq!(same.name, "p");
    assert!(seen(&log, "UPDATE").is_empty());

    // updated_at only; nothing else changes.
    clock.set(0);
    let book = Book::new()
        .set(Book::isbn, "t1")
        .set(Book::title, "T")
        .set(Book::pages, 1)
        .create()
        .on(db)
        .await?;
    clock.set(60);
    let touched = book.touch().on(db).await?;
    assert_eq!(touched.updated_at, at(60));
    assert_eq!((touched.title.as_str(), touched.created_at), ("T", at(0)));
    snap(
        &log,
        db,
        "UPDATE",
        r#"UPDATE "w2_books" SET "updated_at" = ? WHERE "w2_books"."id" = ? RETURNING "id", "isbn", "title", "pages", "created_at", "updated_at""#,
        r#"UPDATE "w2_books" SET "updated_at" = $1 WHERE "w2_books"."id" = $2 RETURNING "id", "isbn", "title", "pages", "created_at", "updated_at""#,
    );

    // Named columns too, all with one clock reading.
    clock.set(0);
    let legacy = Legacy::new().set(Legacy::name, "l").create().on(db).await?;
    assert_eq!((legacy.created_on, legacy.changed_on), (at(0), at(0)));
    assert_eq!(legacy.read_at, None);
    clock.set(90);
    let read = legacy.touch_columns(Legacy::read_at).on(db).await?;
    assert_eq!(read.read_at, Some(at(90)));
    assert_eq!((read.changed_on, read.created_on), (at(90), at(0)));
    Ok(())
}

async fn aliases(db: &Db, clock: &Tick) -> Result<()> {
    clock.set(0);
    let row = Legacy::new().set(Legacy::name, "a").create().on(db).await?;
    assert_eq!((row.created_on, row.changed_on), (at(0), at(0)));
    clock.set(15);
    let row = row.change().set(Legacy::name, "b").update().on(db).await?;
    assert_eq!((row.created_on, row.changed_on), (at(0), at(15)));
    Ok(())
}

async fn every_check(db: &Db, clock: &Tick, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    upserts(db, clock).await?;
    locking(db, clock).await?;
    touching(db, clock).await?;
    aliases(db, clock).await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let clock = Tick::default();
    let db = Db::connect_with(ConnectOptions::new("sqlite::memory:").clock(clock.clone())).await?;
    every_check(&db, &clock, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("w2a_persistence: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let clock = Tick::default();
    let db = Db::connect_with(ConnectOptions::new(url).clock(clock.clone())).await?;
    every_check(&db, &clock, &POSTGRES_DDL).await?;
    for table in ["w2_books", "w2_docs", "w2_legacy", "w2_plain"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
