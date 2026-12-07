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

#[model(table = "mu_shelves")]
#[has_many(pinned: Note, foreign_key = shelf_id, scope = |q| q.filter(Note::pinned.eq(true)))]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub name: String,
}

/// `default_scope { where(archived: false) }`.
#[model(table = "mu_notes", default_scope = live)]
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

#[model(table = "mu_prices")]
pub struct Price {
    pub id: Id<Price>,
    pub amount: Decimal,
}

#[model(table = "mu_events")]
pub struct Event {
    pub id: Id<Event>,
    pub at: Timestamp,
}

const SQLITE_DDL: [&str; 4] = [
    "CREATE TABLE mu_shelves (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE mu_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, \
     shelf_id INTEGER NOT NULL REFERENCES mu_shelves(id), title TEXT NOT NULL, \
     archived BOOLEAN NOT NULL, pinned BOOLEAN NOT NULL)",
    "CREATE TABLE mu_prices (id INTEGER PRIMARY KEY AUTOINCREMENT, amount NUMERIC NOT NULL)",
    "CREATE TABLE mu_events (id INTEGER PRIMARY KEY AUTOINCREMENT, at TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 8] = [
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
];

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }

    // A decimal keeps every place it was given (class: decimal-precision-lost).
    let amount: Decimal = "19.987654".parse().unwrap();
    let saved = Price::new().amount(amount).create(db).await?;
    let read = Price::find(saved.id, db).await?;
    assert_eq!(read.amount, amount);

    // An RFC 3339 text with an offset is the instant it names, not the wall clock
    // (class: timestamp-offset-dropped).
    raw::execute("INSERT INTO mu_events (at) VALUES ('2020-01-01T12:00:00+02:00')")
        .run(db)
        .await?;
    let event = Event::query().first(db).await?.unwrap();
    let expected: Timestamp = "2020-01-01T10:00:00Z".parse().unwrap();
    assert_eq!(event.at, expected);

    // `paginate` owns limit and offset, and the total is of the query without them, even when
    // the caller's query already carried a limit (class: paginate-total-is-window).
    let shelf = Shelf::new().name("main").create(db).await?;
    let mut ids = Vec::new();
    for (title, archived, pinned) in [
        ("a", false, true),
        ("b", true, true),
        ("c", false, false),
        ("d", false, true),
        ("e", false, false),
    ] {
        let note = Note::new()
            .shelf_id(shelf.id)
            .title(title)
            .archived(archived)
            .pinned(pinned)
            .create(db)
            .await?;
        ids.push(note.id);
    }
    let page = Note::query()
        .order_by(Note::id)
        .limit(2)
        .paginate(1, 3, db)
        .await?;
    assert_eq!(page.total_items, 4, "total_items counts every live note");
    assert_eq!(page.items.len(), 3);

    // A relation scope is read together with the target's default scope: pinned and not
    // archived, in a preload and through `related` (class: relation-scope-lost-on-merge).
    let titles = |rows: Vec<Note>| rows.into_iter().map(|n| n.title).collect::<Vec<_>>();
    assert_eq!(
        titles(
            shelf
                .related(Shelf::pinned)
                .order_by(Note::id)
                .all(db)
                .await?
        ),
        ["a", "d"]
    );
    let loaded = Shelf::query()
        .with(Shelf::pinned)
        .filter(Shelf::id.eq(shelf.id))
        .first(db)
        .await?
        .unwrap();
    assert_eq!(loaded.pinned().len(), 2);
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
        eprintln!("mu_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    for statement in [
        "DROP TABLE mu_notes",
        "DROP TABLE mu_shelves",
        "DROP TABLE mu_prices",
        "DROP TABLE mu_events",
    ] {
        raw::execute(statement).run(&db).await?;
    }
    Ok(())
}
