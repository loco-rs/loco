//! D1838: `inverse_of` on a polymorphic `has_many as:`. `related(..).with_seeded(Comment::subject
//! .seeded(record))` hands every row its owner as the reference with no further statement
//! (Rails `has_many :comments, as: :subject, inverse_of: :subject`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

#[model(table_name = "d1838_sm_posts")]
#[has_many(notes: Note, as = subject)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

#[model(table_name = "d1838_sm_pages")]
#[has_many(notes: Note, as = subject)]
pub struct Page {
    pub id: Id<Page>,
    pub title: String,
}

#[model(table_name = "d1838_sm_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Post, Page)]
    pub subject: Subject,
    pub body: String,
}

#[tokio::test]
async fn owner_is_set_without_a_statement() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for ddl in [
        "CREATE TABLE d1838_sm_posts (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
        "CREATE TABLE d1838_sm_pages (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT NOT NULL)",
        "CREATE TABLE d1838_sm_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, subject_id INTEGER NOT NULL, subject_type TEXT NOT NULL, body TEXT NOT NULL)",
    ] {
        raw::execute(ddl).run().on(&db).await.unwrap();
    }
    let post = Post::new()
        .set(Post::title, "P")
        .create()
        .on(&db)
        .await
        .unwrap();
    for body in ["a", "b"] {
        Note::new()
            .set(Note::subject, post.id)
            .set(Note::body, body)
            .create()
            .on(&db)
            .await
            .unwrap();
    }
    let seen = Arc::new(AtomicU64::new(0));
    let counter = Arc::clone(&seen);
    db.on_statement(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    let notes = post
        .related(Post::notes)
        .with_seeded(Note::subject.seeded(SubjectRecord::Post(post.clone())))
        .order(Note::id)
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(
        seen.load(Ordering::SeqCst),
        1,
        "one statement, no owner reads"
    );
    assert_eq!(notes.len(), 2);
    for note in &notes {
        match note.subject() {
            SubjectRecord::Post(p) => assert_eq!(p.title, "P"),
            SubjectRecord::Page(_) => panic!("wrong owner"),
        }
    }
}
