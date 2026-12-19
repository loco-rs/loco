//! `while_preventing_writes(false)` nested in `while_preventing_writes` (unit SR, D1650):
//! `PreventWrites::allowing_writes()` is the executor under the guard, so a write through it
//! lands while the guard still refuses. SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "sr_pw_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

async fn run(db: &Db, ddl: &[&str]) {
    for s in ddl {
        raw::execute(s).run().on(db).await.unwrap();
    }
    let guard = db.preventing_writes();
    assert!(guard.is_preventing_writes());

    let refused = Note::new().set(Note::body, "a").create().on(&guard).await;
    assert!(
        matches!(refused, Err(Error::ReadOnly { .. })),
        "{refused:?}"
    );

    // Nested `while_preventing_writes(false)`: writes through the inner executor land.
    let inner = guard.allowing_writes();
    assert!(!inner.is_preventing_writes());
    let made = Note::new()
        .set(Note::body, "b")
        .create()
        .on(inner)
        .await
        .unwrap();
    assert_eq!(made.body, "b");

    // The guard is untouched: it still refuses, and still reads what was written.
    let again = Note::new().set(Note::body, "c").create().on(&guard).await;
    assert!(matches!(again, Err(Error::ReadOnly { .. })), "{again:?}");
    assert_eq!(Note::query().count().on(&guard).await.unwrap(), 1);
}

#[tokio::test]
async fn sqlite_nested_allow() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    run(
        &db,
        &["CREATE TABLE sr_pw_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, body TEXT NOT NULL)"],
    )
    .await;
}

#[tokio::test]
async fn postgres_nested_allow() {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS sr_pw_notes",
            "CREATE TABLE sr_pw_notes (id bigserial PRIMARY KEY, body text NOT NULL)",
        ],
    )
    .await;
}
