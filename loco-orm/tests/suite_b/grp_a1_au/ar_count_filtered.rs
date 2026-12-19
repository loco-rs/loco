//! A filtered `with_count(rel.filter(..))` and a nested `includes(rel.with_count(..))` (D1342): the
//! count restricted by a condition, and a count loaded for the rows of a preload. Statements and
//! rows on SQLite always, Postgres when `ORM_PG_URL` is set. Guide §357.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "cx_authors")]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "cx_books")]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub kind: String,
}

#[model(table_name = "cx_reviews")]
#[belongs_to(book: Book)]
pub struct Review {
    pub id: Id<Review>,
    pub book_id: Id<Book>,
    pub stars: i32,
}

fn capture(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

fn take(seen: &Arc<Mutex<Vec<String>>>) -> Vec<String> {
    std::mem::take(&mut *seen.lock().unwrap())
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
    let mut ids = Vec::new();
    for (author, kind) in [
        (&ann, "novel"),
        (&ann, "memo"),
        (&ann, "memo"),
        (&bob, "memo"),
    ] {
        ids.push(
            Book::new()
                .set(Book::author_id, author.id)
                .set(Book::kind, kind)
                .create()
                .on(db)
                .await?,
        );
    }
    for (book, stars) in [(0, 5), (0, 1), (0, 5), (1, 4), (3, 5)] {
        Review::new()
            .set(Review::book_id, ids[book].id)
            .set(Review::stars, stars)
            .create()
            .on(db)
            .await?;
    }
    let seen = capture(db);

    // Filtered: only the memos are counted, whatever the other books.
    let authors = Author::query()
        .with_count(Author::books.filter(Book::kind.eq("memo")))
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    let counts: Vec<i64> = authors.iter().map(LoadedAuthor::books_count).collect();
    assert_eq!(counts, [2, 1, 0]);
    let sql = take(&seen);
    assert_eq!(sql.len(), 2, "{sql:?}");
    assert!(
        sql[1].contains("COUNT(*)") && sql[1].contains("cx_books") && sql[1].contains("\"kind\""),
        "{sql:?}"
    );
    // The same relation unfiltered is the full count.
    let all = Author::query()
        .with_count(Author::books)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        all.iter()
            .map(LoadedAuthor::books_count)
            .collect::<Vec<_>>(),
        [3, 1, 0]
    );
    let sql = take(&seen);
    assert!(!sql[1].contains("\"kind\""), "{sql:?}");

    // `count_for` takes the same filtered form.
    let plain = Author::query().order(Author::id).all().on(db).await?;
    assert_eq!(
        Author::count_for(Author::books.filter(Book::kind.eq("novel")), &plain)
            .on(db)
            .await?,
        [1, 0, 0]
    );
    take(&seen);

    // Nested: each preloaded book carries its review count, one statement for all of them.
    let authors = Author::query()
        .includes(Author::books.with_count(Book::reviews))
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    let shape: Vec<Vec<i64>> = authors
        .iter()
        .map(|a| a.books().iter().map(LoadedBook::reviews_count).collect())
        .collect();
    assert_eq!(shape[0].iter().sum::<i64>(), 4);
    assert_eq!(shape[1], [1]);
    assert!(shape[2].is_empty());
    let sql = take(&seen);
    assert_eq!(sql.len(), 3, "authors, books, review counts: {sql:?}");
    assert!(
        sql[2].contains("cx_reviews") && sql[2].contains("COUNT(*)"),
        "{sql:?}"
    );

    // Nested and filtered: only the five-star reviews are counted, the books can be filtered too.
    let authors = Author::query()
        .includes(
            Author::books
                .filter(Book::kind.eq("novel"))
                .with_count(Book::reviews.filter(Review::stars.eq(5))),
        )
        .filter(Author::name.eq("Ann"))
        .all()
        .on(db)
        .await?;
    assert_eq!(authors[0].books().len(), 1);
    assert_eq!(authors[0].books()[0].reviews_count(), 2);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE cx_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE cx_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, kind TEXT NOT NULL)",
            "CREATE TABLE cx_reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL, stars INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_count_filtered: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS cx_reviews",
            "DROP TABLE IF EXISTS cx_books",
            "DROP TABLE IF EXISTS cx_authors",
            "CREATE TABLE cx_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE cx_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, kind text NOT NULL)",
            "CREATE TABLE cx_reviews (id bigserial PRIMARY KEY, book_id bigint NOT NULL, stars integer NOT NULL)",
        ],
    )
    .await?;
    for table in ["cx_reviews", "cx_books", "cx_authors"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
