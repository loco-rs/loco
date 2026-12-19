//! One relation counted twice in one query (D1348): `with_count(rel)` answers `<rel>_count()` and
//! `with_count_as::<Alias, _, _>(rel.filter(..))` answers `count_as::<Alias, _, _>()`, each from its own
//! statement, at the top level and under an include. SQLite always, Postgres when `ORM_PG_URL`
//! is set. Guide §357.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::{count_alias, raw};

#[derive(serde::Serialize)]
#[model(table_name = "ct_authors")]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "ct_books")]
#[belongs_to(author: Author)]
#[has_many(notes: Note)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub published: bool,
}

#[model(table_name = "ct_notes")]
#[belongs_to(book: Book)]
pub struct Note {
    pub id: Id<Note>,
    pub book_id: Id<Book>,
    pub pinned: bool,
}

count_alias!(Published = "published_books");
count_alias!(Pinned = "pinned_notes");

fn capture(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let ann = Author::new()
        .set(Author::name, "Ann")
        .create()
        .on(db)
        .await?;
    let bob = Author::new()
        .set(Author::name, "Bob")
        .create()
        .on(db)
        .await?;
    let mut first = None;
    for (title, published) in [("One", true), ("Two", false), ("Three", true)] {
        let book = Book::new()
            .set(Book::author_id, ann.id)
            .set(Book::title, title)
            .set(Book::published, published)
            .create()
            .on(db)
            .await?;
        first.get_or_insert(book);
    }
    Book::new()
        .set(Book::author_id, bob.id)
        .set(Book::title, "Four")
        .set(Book::published, false)
        .create()
        .on(db)
        .await?;
    let first = first.unwrap();
    for pinned in [true, false, true] {
        Note::new()
            .set(Note::book_id, first.id)
            .set(Note::pinned, pinned)
            .create()
            .on(db)
            .await?;
    }

    // Whole and filtered, one query: each answered by its own accessor.
    let seen = capture(db);
    let authors = Author::query()
        .order(Author::id)
        .with_count(Author::books)
        .with_count_as::<Published, _, _>(Author::books.filter(Book::published.eq(true)))
        .all()
        .on(db)
        .await?;
    let sql = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(
        sql.len(),
        3,
        "parents plus one statement per count: {sql:?}"
    );
    assert_eq!(authors[0].books_count(), 3);
    assert_eq!(authors[0].count_as::<Published, _, _>(), 2);
    assert_eq!(authors[1].books_count(), 1);
    assert_eq!(authors[1].count_as::<Published, _, _>(), 0);
    assert!(
        sql.iter()
            .any(|s| s.contains("COUNT(*)") && s.contains("published")),
        "{sql:?}"
    );
    // Neither order of the two calls changes which accessor answers what.
    let swapped = Author::query()
        .order(Author::id)
        .with_count_as::<Published, _, _>(Author::books.filter(Book::published.eq(true)))
        .with_count(Author::books)
        .all()
        .on(db)
        .await?;
    assert_eq!(swapped[0].books_count(), 3);
    assert_eq!(swapped[0].count_as::<Published, _, _>(), 2);

    // Both serialize, the alias under its own name.
    let json = serde_json::to_value(&authors[0]).unwrap();
    assert_eq!(json["books_count"], 3);
    assert_eq!(json["published_books"], 2);

    // Under an include.
    let authors = Author::query()
        .order(Author::id)
        .includes(
            Author::books
                .order(Book::id)
                .with_count(Book::notes)
                .with_count_as::<Pinned, _, _>(Book::notes.filter(Note::pinned.eq(true))),
        )
        .all()
        .on(db)
        .await?;
    let books = authors[0].books();
    assert_eq!(books[0].notes_count(), 3);
    assert_eq!(books[0].count_as::<Pinned, _, _>(), 2);
    assert_eq!(books[1].notes_count(), 0);
    assert_eq!(books[1].count_as::<Pinned, _, _>(), 0);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE ct_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE ct_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL, published BOOLEAN NOT NULL)",
            "CREATE TABLE ct_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL, pinned BOOLEAN NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_count_twice: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS ct_notes",
            "DROP TABLE IF EXISTS ct_books",
            "DROP TABLE IF EXISTS ct_authors",
            "CREATE TABLE ct_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE ct_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL, published boolean NOT NULL)",
            "CREATE TABLE ct_notes (id bigserial PRIMARY KEY, book_id bigint NOT NULL, pinned boolean NOT NULL)",
        ],
    )
    .await?;
    for table in ["ct_notes", "ct_books", "ct_authors"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
