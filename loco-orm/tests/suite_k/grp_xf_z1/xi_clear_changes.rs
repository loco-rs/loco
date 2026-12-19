//! `clear_changes()` is Rails' `clear_changes_information` (D2802, corpus app `dirtyx2`): every value the changeset holds stays the one
//! in memory, nothing is pending, and an update writes nothing. `clear_change(col)` does it for one column; `will_change(col)` still forces a write.
//! SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xi_clear_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub title: Option<String>,
    pub score: i32,
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for s in ddl {
        raw::execute(s).run().on(db).await?;
    }
    let n = Note::new()
        .set(Note::title, "alpha")
        .set(Note::score, 3)
        .create()
        .on(db)
        .await?;
    let c = n
        .clone()
        .change()
        .set(Note::title, "memory")
        .set(Note::score, 99);
    assert_eq!(c.changed().len(), 2);
    let c = c.clear_changes();
    assert!(!c.has_changes_to_save());
    assert!(c.changes().is_empty());
    assert_eq!(c.attribute(Note::title).as_deref(), Some("memory"));
    assert_eq!(c.attribute(Note::score), Some(99));
    let saved = c.update_saved().on(db).await?;
    assert!(saved.saved_changes().is_empty());
    let stored = Note::find(n.id).on(db).await?;
    assert_eq!((stored.title.as_deref(), stored.score), (Some("alpha"), 3));

    // One column kept, the other still pending; a forced change is written with the same value.
    let c = n
        .clone()
        .change()
        .set(Note::title, "kept")
        .set(Note::score, 8)
        .clear_change(Note::title);
    assert_eq!(c.changed().len(), 1);
    let saved = c.update_saved().on(db).await?;
    assert_eq!(saved.saved_changes().len(), 1);
    let forced = Note::find(n.id)
        .on(db)
        .await?
        .change()
        .will_change(Note::title);
    assert!(forced.will_save_change_to(Note::title));
    assert_eq!(forced.update_saved().on(db).await?.saved_changes().len(), 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &["CREATE TABLE xi_clear_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT, score INTEGER NOT NULL)"]).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_clear_changes: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &["DROP TABLE IF EXISTS xi_clear_notes", "CREATE TABLE xi_clear_notes (id bigserial PRIMARY KEY, title text, score integer NOT NULL)"],
    )
    .await?;
    raw::execute("DROP TABLE xi_clear_notes")
        .run()
        .on(&db)
        .await?;
    Ok(())
}
