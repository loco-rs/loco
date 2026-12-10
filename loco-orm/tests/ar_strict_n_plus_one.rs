//! `strict_loading_n_plus_one` (Rails `strict_loading(mode: :n_plus_one_only)`) and the propagation of
//! a query's strict mark into the includes it holds (D1343). SQLite always, Postgres when
//! `ORM_PG_URL` is set. Guide `querying.md` §358.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table = "np_authors")]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table = "np_books")]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table = "np_reviews")]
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

fn is_violation(error: &Error, model: &str, association: &str) -> bool {
    matches!(error, Error::StrictLoading { model: m, association: a, .. } if *m == model && *a == association)
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run(db).await?;
    }
    let ann = Author::new().name("Ann").create(db).await?;
    let bob = Author::new().name("Bob").create(db).await?;
    let one = Book::new()
        .author_id(ann.id)
        .title("One")
        .create(db)
        .await?;
    Book::new()
        .author_id(ann.id)
        .title("Two")
        .create(db)
        .await?;
    Book::new()
        .author_id(bob.id)
        .title("Three")
        .create(db)
        .await?;
    Review::new().book_id(one.id).create(db).await?;
    let seen = capture(db);

    // Several rows: each is strict, and a lazy read fails unsent.
    let authors = Author::query()
        .strict_loading_n_plus_one()
        .order_by(Author::id)
        .all(db)
        .await?;
    assert_eq!(authors.len(), 2);
    assert!(authors.iter().all(|a| a.is_strict_loading()));
    seen.lock().unwrap().clear();
    let error = authors[0].related(Author::books).all(db).await.unwrap_err();
    assert!(is_violation(&error, "Author", "books"), "{error:?}");
    assert!(seen.lock().unwrap().is_empty());

    // One row (`first`, `find`, or a filter that leaves one): not N+1, so a lazy read is allowed.
    let first = Author::query()
        .strict_loading_n_plus_one()
        .order_by(Author::id)
        .first(db)
        .await?
        .expect("ann");
    assert!(!first.is_strict_loading());
    assert_eq!(first.related(Author::books).all(db).await?.len(), 2);
    let found = Author::query()
        .strict_loading_n_plus_one()
        .find(ann.id, db)
        .await?;
    assert!(!found.is_strict_loading());
    let alone = Author::query()
        .strict_loading_n_plus_one()
        .filter(Author::name.eq("Bob"))
        .all(db)
        .await?;
    assert_eq!(alone.len(), 1);
    assert_eq!(alone[0].related(Author::books).all(db).await?.len(), 1);

    // The always-strict form is unchanged: a single row still refuses.
    let strict = Author::query()
        .strict_loading()
        .filter(Author::name.eq("Bob"))
        .all(db)
        .await?;
    assert!(strict[0].is_strict_loading());

    // A preload reads as usual beside the mark, and the mark does not serialize.
    let authors = Author::query()
        .with(Author::books)
        .strict_loading_n_plus_one()
        .order_by(Author::id)
        .all(db)
        .await?;
    assert_eq!(authors[0].books().len(), 2);
    assert!(authors[0].is_strict_loading());

    // An include in the mode: its children are strict when they were read as several.
    let authors = Author::query()
        .with(Author::books.strict_loading_n_plus_one())
        .order_by(Author::id)
        .all(db)
        .await?;
    assert!(!authors[0].is_strict_loading());
    let books = authors[0].books();
    assert_eq!(books.len(), 2);
    assert!(books.iter().all(|b| b.is_strict_loading()));
    let error = books[0].related(Book::reviews).all(db).await.unwrap_err();
    assert!(is_violation(&error, "Book", "reviews"), "{error:?}");
    // Only Bob's one book: read alone, so lazy reads are allowed.
    let bob_only = Author::query()
        .with(Author::books.strict_loading_n_plus_one())
        .filter(Author::name.eq("Bob"))
        .all(db)
        .await?;
    let three = &bob_only[0].books()[0];
    assert!(!three.is_strict_loading());
    assert!(three.related(Book::reviews).all(db).await?.is_empty());

    // Propagation: the query's mark reaches the includes it already holds, nested ones too.
    let authors = Author::query()
        .with(Author::books.with(Book::reviews))
        .strict_loading()
        .order_by(Author::id)
        .all(db)
        .await?;
    assert!(authors[0].is_strict_loading());
    let book = &authors[0].books()[0];
    assert!(book.is_strict_loading(), "the child is strict too");
    let error = book.related(Book::author).one(db).await.unwrap_err();
    assert!(is_violation(&error, "Book", "author"), "{error:?}");
    let review = &book.reviews()[0];
    assert!(review.is_strict_loading(), "and the grandchildren");
    let error = review.related(Review::book).one(db).await.unwrap_err();
    assert!(is_violation(&error, "Review", "book"), "{error:?}");

    // The mark called before the `with` reaches it too (D1346: call order no longer matters).
    let authors = Author::query()
        .strict_loading()
        .with(Author::books)
        .all(db)
        .await?;
    assert!(authors[0].is_strict_loading());
    assert!(authors[0].books()[0].is_strict_loading());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE np_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE np_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
            "CREATE TABLE np_reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ar_strict_n_plus_one: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS np_reviews",
            "DROP TABLE IF EXISTS np_books",
            "DROP TABLE IF EXISTS np_authors",
            "CREATE TABLE np_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE np_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
            "CREATE TABLE np_reviews (id bigserial PRIMARY KEY, book_id bigint NOT NULL)",
        ],
    )
    .await?;
    for table in ["np_reviews", "np_books", "np_authors"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run(&db)
            .await?;
    }
    Ok(())
}
