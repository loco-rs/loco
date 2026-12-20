//! `Query::find_many` (D169): Rails `find([ids])`. Behaviour on SQLite always and Postgres
//! when `ORM_PG_URL` is set. `docs/guide/querying.md` §73 is `guide_find_many_page`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "q4_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE q4_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS q4_notes",
    "CREATE TABLE q4_notes (id bigserial PRIMARY KEY, title text NOT NULL)",
];

fn keys(ids: &[i64]) -> Vec<Id<Note>> {
    ids.iter().map(|i| Id::new(*i)).collect()
}

#[allow(
    clippy::unused_async,
    reason = "callers await it, like the other async test helpers"
)]
async fn titles(rows: Result<Vec<Note>>) -> Result<Vec<String>> {
    Ok(rows?.into_iter().map(|n| n.title).collect())
}

/// `Note.find([3, 1, 2])`: the rows come back in the order of the keys.
async fn guide_find_many_page(db: &Db) -> Result<()> {
    let notes = Note::query().find_many(keys(&[3, 1, 2])).on(db).await?;
    assert_eq!(
        notes.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(),
        ["c", "a", "b"]
    );
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    for title in ["a", "b", "c", "d"] {
        Note::new().set(Note::title, title).create().on(db).await?;
    }
    guide_find_many_page(db).await?;
    // `limit` and `offset` slice the keys first when there is no order.
    let window = Note::query()
        .offset(1)
        .limit(2)
        .find_many(keys(&[4, 3, 2, 1]))
        .on(db)
        .await;
    assert_eq!(titles(window).await?, ["c", "b"]);
    // An order is the database's: the window applies to the statement.
    let ordered = Note::query()
        .order(Note::id.asc())
        .limit(2)
        .find_many(keys(&[4, 3, 2, 1]))
        .on(db)
        .await;
    assert_eq!(titles(ordered).await?, ["a", "b"]);
    // A repeated key counts once, with or without an order (an ordered find would otherwise
    // expect three rows for the key list [2, 2, 3]).
    let ordered_dupes = Note::query()
        .order(Note::id.asc())
        .find_many(keys(&[3, 2, 2]))
        .on(db)
        .await;
    assert_eq!(titles(ordered_dupes).await?, ["b", "c"]);
    // A repeated key counts once; no keys is no rows.
    assert_eq!(
        Note::query().find_many(keys(&[2, 2])).on(db).await?.len(),
        1
    );
    assert!(Note::query()
        .find_many(Vec::<Id<Note>>::new())
        .on(db)
        .await?
        .is_empty());
    // A missing key is `NotFound`.
    let missing = Note::query().find_many(keys(&[1, 99])).on(db).await;
    assert!(matches!(missing, Err(Error::NotFound { .. })));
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
        eprintln!("q4_find_many: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
