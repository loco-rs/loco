//! Unit XF (D2505): a managed `created_at` / `updated_at` may be `Option<Timestamp>` (Rails allows a NULL stamp). Create and update
//! stamp it, `touch` stamps a NULL one, the cache key of a NULL-stamped row has no timestamp (`notes/1`), a changeset tracks it.
//! SQLite always, PostgreSQL when `ORM_PG_URL` is set.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::common;

use common::dbs;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Db, Dialect};

#[model(table_name = "xfm_notes")]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

async fn schema(db: &Db) {
    let (pk, ts) = if db.dialect() == Dialect::Sqlite {
        ("INTEGER PRIMARY KEY AUTOINCREMENT", "TEXT")
    } else {
        ("bigserial PRIMARY KEY", "timestamptz")
    };
    raw::execute("DROP TABLE IF EXISTS xfm_notes")
        .run()
        .on(db)
        .await
        .unwrap();
    raw::execute(&format!(
        "CREATE TABLE xfm_notes (id {pk}, title text NOT NULL, created_at {ts}, updated_at {ts})"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_nullable_managed_timestamp_is_stamped_and_keyed() {
    for db in dbs("xf_managed_option").await {
        schema(&db).await;
        // Create stamps both; the record holds them.
        let made = Note::new()
            .set(Note::title, "a")
            .create()
            .on(&db)
            .await
            .unwrap();
        assert!(made.created_at.is_some() && made.updated_at.is_some());
        assert_eq!(made.created_at, made.updated_at);
        assert!(made
            .cache_key()
            .starts_with(&format!("notes/{}-", made.id.get())));

        // A row with NULL stamps: the key has no timestamp, an update stamps `updated_at` only, touch stamps it too.
        raw::execute("INSERT INTO xfm_notes (title) VALUES ('blank')")
            .run()
            .on(&db)
            .await
            .unwrap();
        let blank = Note::filter(Note::title.eq("blank"))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!((blank.created_at, blank.updated_at), (None, None));
        assert_eq!(blank.cache_key(), format!("notes/{}", blank.id.get()));
        let updated = blank
            .change()
            .set(Note::title, "blank2")
            .update()
            .on(&db)
            .await
            .unwrap();
        assert!(updated.updated_at.is_some());
        assert_eq!(updated.created_at, None, "an update does not create");
        raw::execute("INSERT INTO xfm_notes (title) VALUES ('blank3')")
            .run()
            .on(&db)
            .await
            .unwrap();
        let third = Note::filter(Note::title.eq("blank3"))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        let touched = third.touch().on(&db).await.unwrap();
        assert!(touched.updated_at.is_some());
        assert!(touched.cache_key().contains('-'));

        // Bulk paths stamp it too: `insert_all`, `touch_all`, and an `update_all` that names it.
        Note::insert_all([
            Note::new().set(Note::title, "m1"),
            Note::new().set(Note::title, "m2"),
        ])
        .run()
        .on(&db)
        .await
        .unwrap();
        let bulk = Note::filter(Note::title.starts_with("m"))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert!(bulk
            .iter()
            .all(|n| n.created_at.is_some() && n.updated_at.is_some()));
        raw::execute("UPDATE xfm_notes SET updated_at = NULL WHERE title LIKE 'm%'")
            .run()
            .on(&db)
            .await
            .unwrap();
        let n = Note::filter(Note::title.starts_with("m"))
            .change()
            .touch_all(None)
            .on(&db)
            .await
            .unwrap();
        assert_eq!(n, 2);
        let after = Note::filter(Note::title.starts_with("m"))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert!(after.iter().all(|n| n.updated_at.is_some()));
    }
}
