//! Unit FC (D198): a create draft reads back what it was given (`NewX::attribute`, Rails' reader on
//! an unsaved record) and a callback hook writes through its own executor (`update_in_hook`,
//! Rails' `update_attribute` inside `after_create`). SQLite always, Postgres when `ORM_PG_URL` is set.
//! `docs/guide/querying.md` §103 is `guide_draft_and_hook`.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Dialect;
use std::sync::{Arc, Mutex};

/// A note whose creation stamps its `tag` from an `after_write` hook.
#[model(table_name = "fc_notes", callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
    pub tag: Option<String>,
}

impl Callbacks for Note {
    async fn after_write<E: Executor>(&self, op: Op, db: &E) -> Result<()> {
        if op == Op::Create {
            self.clone()
                .change()
                .set(Self::tag, "hooked")
                .update_in_hook()
                .on(db)
                .await?;
        }
        Ok(())
    }
}

const SQLITE_DDL: &str =
    "CREATE TABLE fc_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL, tag TEXT)";
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS fc_notes",
    "CREATE TABLE fc_notes (id bigserial PRIMARY KEY, title text NOT NULL, tag text)",
];

async fn guide_draft_and_hook(db: &Db, dialect: Dialect) -> Result<()> {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = Arc::clone(&log);
    db.on_statement(move |event| hook.lock().unwrap().push(event.sql().to_owned()));

    // A draft reads back what it holds; an unset column and a NULL read as `None`.
    let draft = Note::new().set(Note::title, "first");
    assert_eq!(draft.attribute(Note::title).as_deref(), Some("first"));
    assert_eq!(draft.attribute(Note::tag), None);
    let draft = Note::new().set(Note::title, "second").set(Note::tag, "t");
    assert_eq!(draft.attribute(Note::title).as_deref(), Some("second"));
    assert_eq!(draft.attribute(Note::tag).as_deref(), Some("t"));

    // The hook's own write runs on the write's transaction, after the INSERT.
    log.lock().unwrap().clear();
    let created = db
        .transaction(async |tx| {
            Note::new()
                .set(Note::title, "hooked note")
                .create()
                .on(tx)
                .await
        })
        .await?;
    let stored = Note::find(created.id).on(db).await?;
    assert_eq!(stored.tag.as_deref(), Some("hooked"));
    let ph = if dialect == Dialect::Sqlite {
        "?"
    } else {
        "$1"
    };
    let sent = log.lock().unwrap().clone();
    let update = sent
        .iter()
        .find(|s| s.starts_with("UPDATE"))
        .expect("the hook's UPDATE");
    assert!(
        update.starts_with(&format!(
            r#"UPDATE "fc_notes" SET "tag" = {ph} WHERE "fc_notes"."id" = "#
        )),
        "{update}"
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute(SQLITE_DDL).run().on(&db).await?;
    guide_draft_and_hook(&db, Dialect::Sqlite).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("fc_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    for ddl in POSTGRES_DDL {
        raw::execute(ddl).run().on(&db).await?;
    }
    guide_draft_and_hook(&db, Dialect::Postgres).await?;
    raw::execute("DROP TABLE fc_notes").run().on(&db).await?;
    Ok(())
}
