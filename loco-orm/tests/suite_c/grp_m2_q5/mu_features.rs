//! Unit MU (D227): tests written for the defect classes the hand-written mutants of KPI 8 got
//! past the suite: a decimal rounded on its way into SQLite, a paginated query that already
//! has a limit, a relation scope merged with the target's default scope, and an RFC 3339
//! timestamp with an offset. Behaviour runs against SQLite always and PostgreSQL when
//! `ORM_PG_URL` is set.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "mu_shelves")]
#[has_many(pinned: Note, foreign_key = shelf_id, scope = |q| q.filter(Note::pinned.eq(true)))]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub name: String,
}

/// `default_scope { where(archived: false) }`.
#[model(table_name = "mu_notes", default_scope = live)]
#[belongs_to(shelf: Shelf)]
pub struct Note {
    pub id: Id<Note>,
    pub shelf_id: Id<Shelf>,
    pub title: String,
    pub archived: bool,
    pub pinned: bool,
}

fn live(q: Query<Note>) -> Query<Note> {
    q.filter(Note::archived.eq(false))
}

#[model(table_name = "mu_prices")]
pub struct Price {
    pub id: Id<Price>,
    pub amount: Decimal,
}

/// Rails `Cpk::Book`: keyed by `(author_id, id)`.
#[model(table_name = "mu_cpk_books", primary_key = (author_id, id))]
pub struct CpkBook {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
}

#[model(table_name = "mu_events")]
pub struct Event {
    pub id: Id<Event>,
    pub at: Timestamp,
}

const SQLITE_DDL: [&str; 5] = [
    "CREATE TABLE mu_shelves (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE mu_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shelf_id INTEGER NOT NULL REFERENCES mu_shelves(id), title TEXT NOT NULL, \
     archived BOOLEAN NOT NULL, pinned BOOLEAN NOT NULL)",
    "CREATE TABLE mu_prices (id INTEGER PRIMARY KEY AUTOINCREMENT, amount NUMERIC NOT NULL)",
    "CREATE TABLE mu_events (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT NOT NULL)",
    "CREATE TABLE mu_cpk_books (author_id INTEGER NOT NULL, id INTEGER NOT NULL, \
     title TEXT NOT NULL, PRIMARY KEY (author_id, id))",
];

const POSTGRES_DDL: [&str; 10] = [
    "DROP TABLE IF EXISTS mu_cpk_books",
    "DROP TABLE IF EXISTS mu_notes",
    "DROP TABLE IF EXISTS mu_shelves",
    "DROP TABLE IF EXISTS mu_prices",
    "DROP TABLE IF EXISTS mu_events",
    "CREATE TABLE mu_shelves (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE mu_notes (id bigserial PRIMARY KEY, \
     shelf_id bigint NOT NULL REFERENCES mu_shelves(id), title text NOT NULL, \
     archived boolean NOT NULL, pinned boolean NOT NULL)",
    "CREATE TABLE mu_prices (id bigserial PRIMARY KEY, amount numeric(14,6) NOT NULL)",
    "CREATE TABLE mu_events (id bigserial PRIMARY KEY, at timestamptz NOT NULL)",
    "CREATE TABLE mu_cpk_books (author_id bigint NOT NULL, id bigint NOT NULL, \
     title text NOT NULL, PRIMARY KEY (author_id, id))",
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }

    // A decimal keeps every place it was given (class: decimal-precision-lost).
    let amount: Decimal = "19.987654".parse().unwrap();
    let saved = Price::new()
        .set(Price::amount, amount)
        .create()
        .on(db)
        .await?;
    let read = Price::find(saved.id).on(db).await?;
    assert_eq!(read.amount, amount);

    // An RFC 3339 text with an offset is the instant it names, not the wall clock
    // (class: timestamp-offset-dropped).
    raw::execute("INSERT INTO mu_events (at) VALUES ('2020-01-01T12:00:00+02:00')")
        .run()
        .on(db)
        .await?;
    let event = Event::query().first().on(db).await?.unwrap();
    let expected: Timestamp = "2020-01-01T10:00:00Z".parse().unwrap();
    assert_eq!(event.at, expected);

    // `paginate` owns limit and offset, and the total is of the query without them, even when
    // the caller's query already carried a limit (class: paginate-total-is-window).
    let shelf = Shelf::new()
        .set(Shelf::name, "main")
        .create()
        .on(db)
        .await?;
    let mut ids = Vec::new();
    for (title, archived, pinned) in [
        ("a", false, true),
        ("b", true, true),
        ("c", false, false),
        ("d", false, true),
        ("e", false, false),
    ] {
        let note = Note::new()
            .set(Note::shelf_id, shelf.id)
            .set(Note::title, title)
            .set(Note::archived, archived)
            .set(Note::pinned, pinned)
            .create()
            .on(db)
            .await?;
        ids.push(note.id);
    }
    let page = Note::query()
        .order(Note::id)
        .limit(2)
        .paginate(1, 3)
        .on(db)
        .await?;
    assert_eq!(page.total_items, 4, "total_items counts every live note");
    assert_eq!(page.items.len(), 3);

    // `Model::count` reads through the default scope like every other finder
    // (class: count-skips-default-scope); `unscoped` sees the archived note too.
    assert_eq!(Note::count().on(db).await?, 4);
    assert_eq!(Note::unscoped().count().on(db).await?, 5);

    // A composite key is compared component by component in declaration order: `(1, 2)` and
    // `(2, 1)` are two rows, and each is found by its own key.
    CpkBook::new()
        .set(CpkBook::author_id, 1)
        .set(CpkBook::id, 2)
        .set(CpkBook::title, "one-two")
        .create()
        .on(db)
        .await?;
    CpkBook::new()
        .set(CpkBook::author_id, 2)
        .set(CpkBook::id, 1)
        .set(CpkBook::title, "two-one")
        .create()
        .on(db)
        .await?;
    assert_eq!(CpkBook::find((1, 2)).on(db).await?.title, "one-two");
    assert_eq!(CpkBook::find((2, 1)).on(db).await?.title, "two-one");
    assert!(matches!(
        CpkBook::find((2, 2)).on(db).await,
        Err(Error::NotFound { .. })
    ));
    // `find_many` addresses rows by the same key.
    let many = CpkBook::find_many([(1, 2)]).on(db).await?;
    assert_eq!(many.len(), 1);
    assert_eq!(many[0].title, "one-two");

    // A batch walk of a composite key moves its cursor on `(author_id, id) > last`. The walk
    // is bounded so a wrong cursor fails by assertion instead of looping.
    let mut walked = Vec::new();
    let walk = CpkBook::query()
        .batch_size(1)
        .find_each(async |book| {
            walked.push((book.author_id, book.id));
            if walked.len() > 6 {
                return Err(Error::Configuration(
                    "the batch walk did not end".to_owned(),
                ));
            }
            Ok(())
        })
        .on(db)
        .await;
    walk?;
    assert_eq!(walked, [(1, 2), (2, 1)]);

    // A relation scope is read together with the target's default scope: pinned and not
    // archived, in a preload and through `related` (class: default-scope-dropped-by-relation-scope).
    let titles = |rows: Vec<Note>| rows.into_iter().map(|n| n.title).collect::<Vec<_>>();
    assert_eq!(
        titles(
            shelf
                .related(Shelf::pinned)
                .order(Note::id)
                .all()
                .on(db)
                .await?
        ),
        ["a", "d"]
    );
    let loaded = Shelf::query()
        .includes(Shelf::pinned)
        .filter(Shelf::id.eq(shelf.id))
        .first()
        .on(db)
        .await?
        .unwrap();
    assert_eq!(loaded.pinned().len(), 2);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    Box::pin(every_check(&db, &SQLITE_DDL)).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("mu_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    Box::pin(every_check(&db, &POSTGRES_DDL)).await?;
    for statement in [
        "DROP TABLE mu_notes",
        "DROP TABLE mu_shelves",
        "DROP TABLE mu_prices",
        "DROP TABLE mu_events",
        "DROP TABLE mu_cpk_books",
    ] {
        raw::execute(statement).run().on(&db).await?;
    }
    Ok(())
}
