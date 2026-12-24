//! `record.strict_loading_n_plus_one()` (Rails `strict_loading!(mode: :n_plus_one_only)`) and the propagation of
//! a query's strict mark into the includes it holds. SQLite always, Postgres when
//! `ORM_PG_URL` is set. Guide `querying.md` §358.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "np_authors")]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "np_books")]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "np_reviews")]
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
    let one = Book::new()
        .set(Book::author_id, ann.id)
        .set(Book::title, "One")
        .create()
        .on(db)
        .await?;
    Book::new()
        .set(Book::author_id, ann.id)
        .set(Book::title, "Two")
        .create()
        .on(db)
        .await?;
    Book::new()
        .set(Book::author_id, bob.id)
        .set(Book::title, "Three")
        .create()
        .on(db)
        .await?;
    Review::new()
        .set(Review::book_id, one.id)
        .create()
        .on(db)
        .await?;
    let seen = capture(db);

    // Rails `author.strict_loading!(mode: :n_plus_one_only)`: the record may lazy-load anything ...
    let author = Author::find(ann.id)
        .on(db)
        .await?
        .strict_loading_n_plus_one();
    assert!(author.is_strict_loading());
    seen.lock().unwrap().clear();
    let books = author.related(Author::books).all().on(db).await?;
    assert_eq!(books.len(), 2);
    assert_eq!(seen.lock().unwrap().len(), 1);
    // ... and the rows a lazily read has_many returns are strict: the N+1 one level down.
    assert!(books.iter().all(LoadedBook::is_strict_loading));
    // A query built on the association hands the mode on as well.
    let books = author.related(Author::books).order(Book::id).all();
    let books = books.on(db).await?;
    assert!(!books.is_empty());
    assert!(books.iter().all(LoadedBook::is_strict_loading));
    seen.lock().unwrap().clear();
    let error = books[0]
        .related(Book::reviews)
        .all()
        .on(db)
        .await
        .unwrap_err();
    assert!(is_violation(&error, "Book", "reviews"), "{error:?}");
    assert!(seen.lock().unwrap().is_empty());
    // A belongs_to read is as ever (Rails marks only a has_many's rows).
    let book = Book::find(one.id).on(db).await?.strict_loading_n_plus_one();
    assert_eq!(book.related(Book::author).sole().on(db).await?.name, "Ann");
    assert_eq!(book.related(Book::reviews).all().on(db).await?.len(), 1);

    // The always-strict form is unchanged: a lazy read fails.
    let strict = Author::query()
        .strict_loading()
        .filter(Author::name.eq("Bob"))
        .all()
        .on(db)
        .await?;
    assert!(strict[0].is_strict_loading());

    // Propagation: the query's mark reaches the includes it already holds, nested ones too.
    let authors = Author::query()
        .includes(Author::books.includes(Book::reviews))
        .strict_loading()
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert!(authors[0].is_strict_loading());
    let book = &authors[0].books()[0];
    assert!(book.is_strict_loading(), "the child is strict too");
    let error = book.related(Book::author).sole().on(db).await.unwrap_err();
    assert!(is_violation(&error, "Book", "author"), "{error:?}");
    let review = &book.reviews()[0];
    assert!(review.is_strict_loading(), "and the grandchildren");
    let error = review
        .related(Review::book)
        .sole()
        .on(db)
        .await
        .unwrap_err();
    assert!(is_violation(&error, "Review", "book"), "{error:?}");

    // The mark called before the `includes` reaches it too (call order no longer matters).
    let authors = Author::query()
        .strict_loading()
        .includes(Author::books)
        .all()
        .on(db)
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
    let Ok(url) = crate::common::pg_url() else {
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
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
