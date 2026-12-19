//! `strict_loading` (D1326): a mark on the query (`Query::strict_loading`) and on each row
//! (`Record::strict_loading` / `is_strict_loading`, Rails `strict_loading!` / `strict_loading?`).
//! A lazy `related(..)` of a strict row is `Error::StrictLoading` and sends no statement; what
//! was preloaded reads as before. SQLite always, Postgres when `ORM_PG_URL` is set. Guide
//! `associations.md` §8.2 / `querying.md` §353.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[derive(serde::Serialize)]
#[model(table_name = "sl_authors")]
#[has_many(books: Book)]
#[has_many(reviews: Review, through = books, source = reviews)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[derive(serde::Serialize)]
#[model(table_name = "sl_books")]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "sl_reviews")]
#[belongs_to(book: Book)]
pub struct Review {
    pub id: Id<Review>,
    pub book_id: Id<Book>,
}

fn capture(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

fn violation(error: &Error, model: &str, association: &str) {
    match error {
        Error::StrictLoading {
            model: m,
            association: a,
            ..
        } => {
            assert_eq!((*m, *a), (model, association));
        }
        other => panic!("expected StrictLoading, got {other:?}"),
    }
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
    let book = Book::new()
        .set(Book::author_id, ann.id)
        .set(Book::title, "One")
        .create()
        .on(db)
        .await?;
    Review::new()
        .set(Review::book_id, book.id)
        .create()
        .on(db)
        .await?;
    let seen = capture(db);

    // A plain row is not strict, and reads lazily as ever.
    let plain = Author::find(ann.id).on(db).await?;
    assert!(!plain.is_strict_loading());
    assert_eq!(plain.related(Author::books).all().on(db).await?.len(), 1);

    // The query mark: every row is strict, preloads still read, `related` fails unsent.
    let authors = Author::query()
        .strict_loading()
        .includes(Author::books)
        .all()
        .on(db)
        .await?;
    let author = &authors[0];
    assert!(author.is_strict_loading());
    assert_eq!(author.books().len(), 1, "a preload reads as usual");
    seen.lock().unwrap().clear();
    let error = author
        .related(Author::books)
        .all()
        .on(db)
        .await
        .unwrap_err();
    violation(&error, "Author", "books");
    let error = author
        .related_unscoped(Author::books)
        .all()
        .on(db)
        .await
        .unwrap_err();
    violation(&error, "Author", "books");
    let error = author
        .related_through(Author::reviews)
        .all()
        .on(db)
        .await
        .unwrap_err();
    violation(&error, "Author", "reviews");
    assert!(seen.lock().unwrap().is_empty(), "no statement was sent");
    assert!(error.to_string().contains("strict_loading"));
    assert_eq!(error.label(), "strict_loading");

    // The mark on a row (Rails `strict_loading!`): a plain record, and a loaded one.
    let strict = Author::find(ann.id).on(db).await?.strict_loading();
    assert!(strict.is_strict_loading());
    assert!(strict.related(Author::books).all().on(db).await.is_err());
    assert_eq!(strict.name, "Ann", "it is still the record");
    let loaded = Author::query()
        .includes(Author::books)
        .first()
        .on(db)
        .await?
        .expect("ann");
    assert!(!loaded.is_strict_loading());
    let loaded = loaded.strict_loading();
    assert!(loaded.is_strict_loading());
    assert_eq!(loaded.books().len(), 1);
    assert!(loaded.related(Author::books).all().on(db).await.is_err());

    // Serialized as if unmarked; `into_parts` carries a `()` for the mark.
    let json = serde_json::to_value(&loaded).expect("serialize");
    assert_eq!(json["name"], "Ann");
    assert_eq!(json["books"].as_array().map(Vec::len), Some(1));

    // The children of an include are strict when the include says so.
    let authors = Author::query()
        .includes(Author::books.strict_loading())
        .all()
        .on(db)
        .await?;
    let book = &authors[0].books()[0];
    assert!(book.is_strict_loading());
    let error = book.related(Book::reviews).all().on(db).await.unwrap_err();
    violation(&error, "Book", "reviews");
    assert!(!authors[0].is_strict_loading());
    assert!(authors[0].related(Author::books).all().on(db).await.is_ok());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE sl_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE sl_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
            "CREATE TABLE sl_reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_strict_loading: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS sl_reviews",
            "DROP TABLE IF EXISTS sl_books",
            "DROP TABLE IF EXISTS sl_authors",
            "CREATE TABLE sl_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE sl_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
            "CREATE TABLE sl_reviews (id bigserial PRIMARY KEY, book_id bigint NOT NULL)",
        ],
    )
    .await?;
    for table in ["sl_reviews", "sl_books", "sl_authors"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
