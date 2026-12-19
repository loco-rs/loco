//! A value its column type refuses to serialise is held as the model's value (D531): it can be
//! assigned again and read back, and only the write fails, before anything is sent. SQL snapshots
//! for SQLite and Postgres; the behaviour runs against SQLite always and Postgres when `ORM_PG_URL`
//! is set. `docs/guide/querying.md` §162 is `guide_held_value`.

// Tests fail by panicking.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use loco_orm::Dialect;

/// Text that serialises, except a value starting with `!`, which the database cannot take.
pub struct Picky;

impl AttributeType for Picky {
    type Value = String;
    type Db = String;
    fn cast(input: AttributeInput) -> Result<Option<String>> {
        Ok(match input {
            AttributeInput::Text(text) => Some(text),
            _ => None,
        })
    }
    fn deserialize(db: String) -> String {
        db
    }
    fn serialize(value: &String) -> String {
        value.clone()
    }
    fn try_serialize(value: &String) -> std::result::Result<String, String> {
        if value.starts_with('!') {
            Err(format!("{value} is invalid for the database"))
        } else {
            Ok(value.clone())
        }
    }
}

#[model(table_name = "py_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: Option<Attr<Picky>>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE py_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT)"];

const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS py_notes",
    "CREATE TABLE py_notes (id bigserial PRIMARY KEY, body text)",
];

fn picky(text: &str) -> Attr<Picky> {
    Attr(text.to_owned())
}

#[test]
fn held_value_fails_when_rendered() {
    let rendered = |d: Dialect, text: &str| {
        Note::query()
            .filter(Note::body.eq(picky(text)))
            .select(Note::id)
            .to_sql(d)
            .unwrap_or_else(|e| format!("error: {e}"))
    };
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        let ok = rendered(dialect, "fine");
        assert!(ok.starts_with("SELECT"), "{ok}");
        let bad = rendered(dialect, "!no");
        assert!(bad.contains("!no is invalid for the database"), "{bad}");
    }
}

/// `note.body = "!first"; note.body = "!second"; note.body` — then the write fails.
async fn guide_held_value(db: &Db) -> Result<()> {
    let note = Note::new()
        .set(Note::body, picky("!first"))
        .set(Note::body, picky("!second"));
    assert_eq!(
        note.attribute(Note::body).map(|a| a.0),
        Some("!second".to_owned())
    );
    assert!(note.create().on(db).await.is_err());
    Ok(())
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    guide_held_value(db).await?;
    // Nothing was written, and a value the type accepts afterwards writes normally.
    assert_eq!(Note::query().count().on(db).await?, 0);
    let saved = Note::new()
        .set(Note::body, picky("!bad"))
        .set(Note::body, picky("good"))
        .create()
        .on(db)
        .await?;
    assert_eq!(saved.body.map(|a| a.0), Some("good".to_owned()));
    assert_eq!(Note::query().count().on(db).await?, 1);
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
        eprintln!("py_held: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await?;
    raw::execute("DROP TABLE py_notes").run().on(&db).await?;
    Ok(())
}
