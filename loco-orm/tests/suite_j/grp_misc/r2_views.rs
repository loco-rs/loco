//! R2: `#[model(view)]` (read-only, keyed only by an explicit `#[primary_key]`) and
//! `#[model(primary_key = none)]` (writable, no key), on SQLite and (with `ORM_PG_URL`)
//! Postgres. The examples of `docs/guide/basics.md` §4.1 are the items between
//! the `// guide:` markers here, verbatim. The compile-time halves are
//! `tests/ui/r2_view_*.rs` and `tests/ui/r2_keyless_*.rs`.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use super::common;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::Model;

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: String,
    pub format: String,
    pub status: i32,
}

// guide: view
/// `CREATE VIEW paperbacks AS SELECT name, status FROM books WHERE format = 'paperback'`
#[model(view, table_name = "paperbacks")]
pub struct Paperback {
    pub name: String,
    pub status: i32,
}

/// A view that exposes the table's key: mark it, a view never assumes `id`.
#[model(view, table_name = "ebooks")]
pub struct Ebook {
    #[primary_key]
    pub id: Id<Book>,
    pub name: String,
}
// end guide

/// A view with an `id` column that is not marked: no key.
#[model(view, table_name = "ebooks")]
pub struct EbookRow {
    pub id: Id<Book>,
    pub name: String,
}

// guide: keyless
/// An append-only log with no primary key.
#[model(table_name = "events", primary_key = none)]
pub struct Event {
    pub name: String,
    pub hits: i32,
}
// end guide

async fn setup(db: &Db) {
    for statement in [
        "DROP VIEW IF EXISTS paperbacks",
        "DROP VIEW IF EXISTS ebooks",
        "DROP TABLE IF EXISTS books",
        "DROP TABLE IF EXISTS events",
        "CREATE TABLE books (id INTEGER PRIMARY KEY, name TEXT NOT NULL, \
         format TEXT NOT NULL, status INTEGER NOT NULL)",
        "CREATE TABLE events (name TEXT NOT NULL, hits INTEGER NOT NULL)",
        "CREATE VIEW paperbacks AS SELECT name, status FROM books \
         WHERE format = 'paperback'",
        "CREATE VIEW ebooks AS SELECT id, name FROM books WHERE format = 'ebook'",
    ] {
        raw::execute(statement).run().on(db).await.unwrap();
    }
    for (id, name, format, status) in [
        (1, "Agile Web Development with Rails", "paperback", 2),
        (2, "Ruby for Rails", "ebook", 0),
        (3, "Domain Driven Design", "hardcover", 1),
    ] {
        Book::new()
            .set(Book::id, Id::new(id))
            .set(Book::name, name)
            .set(Book::format, format)
            .set(Book::status, status)
            .create()
            .on(db)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn a_view_reads_like_a_table() {
    for db in common::dbs("r2_views_read").await {
        setup(&db).await;
        let rows = Paperback::all().on(&db).await.unwrap();
        assert_eq!(
            rows,
            vec![Paperback {
                name: "Agile Web Development with Rails".into(),
                status: 2,
            }]
        );
        let names = Paperback::query()
            .filter(Paperback::status.eq(2))
            .select(Paperback::name)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(names, vec!["Agile Web Development with Rails".to_owned()]);
    }
}

/// The column marked as the key, as Rails' `Model.primary_key`.
fn key<M: Model>() -> Option<&'static str> {
    M::COLUMNS.iter().find(|c| c.primary_key).map(|c| c.name)
}

#[tokio::test]
async fn a_view_is_keyed_only_by_an_explicit_key() {
    for db in common::dbs("r2_views_key").await {
        setup(&db).await;
        let ebook = Ebook::find(Id::new(2)).on(&db).await.unwrap();
        assert_eq!(ebook.name, "Ruby for Rails");
        let again = ebook.reload().on(&db).await.unwrap();
        assert_eq!(again, ebook);
    }
    assert_eq!(key::<Ebook>(), Some("id"));
    assert_eq!(key::<EbookRow>(), None);
    assert_eq!(key::<Paperback>(), None);
    assert_eq!(key::<Event>(), None);
}

#[tokio::test]
async fn a_keyless_table_is_written_in_bulk() {
    for db in common::dbs("r2_views_keyless").await {
        setup(&db).await;
        let first = Event::new()
            .set(Event::name, "signup")
            .set(Event::hits, 1)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(first.name, "signup");
        let tx = db.begin().await.unwrap();
        Event::insert_all([
            Event::new().set(Event::name, "login").set(Event::hits, 1),
            Event::new().set(Event::name, "login").set(Event::hits, 2),
        ])
        .run()
        .on(&tx)
        .await
        .unwrap();
        tx.commit().await.unwrap();
        let changed = Event::filter(Event::name.eq("login"))
            .change()
            .set(Event::hits, 5)
            .update_all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(changed, 2);
        let deleted = Event::filter(Event::name.eq("signup"))
            .delete_all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(deleted, 1);
        let hits = Event::query()
            .select(Event::hits)
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(hits, vec![5, 5]);
    }
}
