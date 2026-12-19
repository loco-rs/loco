//! `Author::books.order(..).limit_per_parent(n)` (D1325): the first `n` rows of each parent in
//! one windowed preload statement. SQLite always, Postgres when `ORM_PG_URL` is set. Guide
//! `querying.md` §352.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "lp_authors")]
#[has_many(books: Book)]
#[has_many(reviews: Review, through = books, source = reviews)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "lp_books")]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "lp_reviews")]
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
    let _cy = Author::new()
        .set(Author::name, "Cy")
        .create()
        .on(db)
        .await?;
    let mut ann_books = Vec::new();
    for title in ["a1", "a2", "a3", "a4"] {
        ann_books.push(
            Book::new()
                .set(Book::author_id, ann.id)
                .set(Book::title, title)
                .create()
                .on(db)
                .await?,
        );
    }
    for title in ["b1", "b2"] {
        Book::new()
            .set(Book::author_id, bob.id)
            .set(Book::title, title)
            .create()
            .on(db)
            .await?;
    }
    // Ann's newest book has two reviews, her oldest three.
    for book in [
        &ann_books[3],
        &ann_books[3],
        &ann_books[0],
        &ann_books[0],
        &ann_books[0],
    ] {
        Review::new()
            .set(Review::book_id, book.id)
            .create()
            .on(db)
            .await?;
    }

    let seen = capture(db);

    // The newest two books of each author, in one statement for the books.
    seen.lock().unwrap().clear();
    let authors = Author::query()
        .includes(Author::books.order(Book::id.desc()).limit_per_parent(2))
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    let titles: Vec<Vec<String>> = authors
        .iter()
        .map(|a| a.books().iter().map(|b| b.title.clone()).collect())
        .collect();
    assert_eq!(titles, [vec!["a4", "a3"], vec!["b2", "b1"], vec![]]);
    let statements = seen.lock().unwrap().clone();
    assert_eq!(statements.len(), 2, "{statements:?}");
    assert!(
        statements[1].contains("ROW_NUMBER() OVER (PARTITION BY"),
        "{statements:?}"
    );
    assert!(statements[1].contains("__rn"), "{statements:?}");

    // `n` larger than the rows there are: everything. `0`: nothing.
    let authors = Author::query()
        .includes(Author::books.order(Book::id).limit_per_parent(10))
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(authors[0].books().len(), 4);
    let authors = Author::query()
        .includes(Author::books.order(Book::id).limit_per_parent(0))
        .all()
        .on(db)
        .await?;
    assert!(authors.iter().all(|a| a.books().is_empty()));

    // A `through` relation: the key is a joined column, carried out of the derived table.
    let authors = Author::query()
        .includes(Author::reviews.limit_per_parent(2))
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    let counts: Vec<usize> = authors.iter().map(|a| a.reviews().len()).collect();
    assert_eq!(counts, [2, 0, 0]);

    // Nested loads and a filter ride on the windowed rows.
    let authors = Author::query()
        .includes(
            Author::books
                .filter(Book::title.ne("a4"))
                .order(Book::id.desc())
                .limit_per_parent(1)
                .includes(Book::reviews),
        )
        .filter(Author::name.eq("Ann"))
        .all()
        .on(db)
        .await?;
    let books = authors[0].books();
    assert_eq!(books.len(), 1);
    assert_eq!(books[0].title, "a3");
    assert_eq!(books[0].reviews().len(), 0);

    // Beside a `with_count`: the count is not limited.
    let authors = Author::query()
        .includes(Author::books.order(Book::id.desc()).limit_per_parent(1))
        .with_count(Author::books)
        .filter(Author::name.eq("Ann"))
        .all()
        .on(db)
        .await?;
    assert_eq!(authors[0].books().len(), 1);
    assert_eq!(authors[0].books_count(), 4);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE lp_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE lp_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
            "CREATE TABLE lp_reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_limit_per_parent: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS lp_reviews",
            "DROP TABLE IF EXISTS lp_books",
            "DROP TABLE IF EXISTS lp_authors",
            "CREATE TABLE lp_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE lp_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
            "CREATE TABLE lp_reviews (id bigserial PRIMARY KEY, book_id bigint NOT NULL)",
        ],
    )
    .await?;
    for table in ["lp_reviews", "lp_books", "lp_authors"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
