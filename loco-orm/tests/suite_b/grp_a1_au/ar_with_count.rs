//! `Query::with_count(Model::relation)` (D1324): the number of rows a `has_many` reaches, loaded
//! next to the rows in one extra statement, as `<relation>_count()`. SQLite always, Postgres
//! when `ORM_PG_URL` is set. Guide `querying.md` §351.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[derive(serde::Serialize)]
#[model(table_name = "wc_authors")]
#[has_many(books: Book)]
#[has_many(reviews: Review, through = books, source = reviews)]
#[has_many(memos: Book, foreign_key = author_id, scope = |q| q.filter(Book::kind.eq("memo")))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "wc_books")]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub kind: String,
}

#[model(table_name = "wc_reviews")]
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
    let one = Book::new()
        .set(Book::author_id, ann.id)
        .set(Book::title, "One")
        .set(Book::kind, "novel")
        .create()
        .on(db)
        .await?;
    let _two = Book::new()
        .set(Book::author_id, ann.id)
        .set(Book::title, "Two")
        .set(Book::kind, "memo")
        .create()
        .on(db)
        .await?;
    let _three = Book::new()
        .set(Book::author_id, bob.id)
        .set(Book::title, "Three")
        .set(Book::kind, "memo")
        .create()
        .on(db)
        .await?;
    for _ in 0..3 {
        Review::new()
            .set(Review::book_id, one.id)
            .create()
            .on(db)
            .await?;
    }

    let seen = capture(db);

    // One statement for the rows, one for all the counts; a row with nothing counts 0.
    seen.lock().unwrap().clear();
    let authors = Author::query()
        .with_count(Author::books)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    let counts: Vec<i64> = authors.iter().map(LoadedAuthor::books_count).collect();
    assert_eq!(counts, [2, 1, 0]);
    let statements = seen.lock().unwrap().clone();
    assert_eq!(statements.len(), 2, "{statements:?}");
    assert!(statements[1].contains("COUNT(*)"), "{statements:?}");
    assert_eq!(authors[0].name, "Ann", "the row is still the model");

    // A `through` relation counts the far table; a scoped one counts what `related` reads.
    let authors = Author::query()
        .with_count(Author::reviews)
        .with_count(Author::memos)
        .order(Author::id)
        .all()
        .on(db)
        .await?;
    let reviews: Vec<i64> = authors.iter().map(LoadedAuthor::reviews_count).collect();
    let memos: Vec<i64> = authors.iter().map(LoadedAuthor::memos_count).collect();
    assert_eq!(reviews, [3, 0, 0]);
    assert_eq!(memos, [1, 1, 0]);

    // Beside a preload, in any order, and with the rows filtered.
    let authors = Author::query()
        .includes(Author::books)
        .with_count(Author::reviews)
        .filter(Author::name.eq("Ann"))
        .all()
        .on(db)
        .await?;
    assert_eq!(authors.len(), 1);
    assert_eq!(authors[0].books().len(), 2);
    assert_eq!(authors[0].reviews_count(), 3);

    // Ownership: `into_parts` gives the count in load order.
    let (author, (count, ())) = Author::query()
        .with_count(Author::books)
        .filter(Author::name.eq("Bob"))
        .first()
        .on(db)
        .await?
        .expect("bob")
        .into_parts();
    assert_eq!(author.name, "Bob");
    assert_eq!(count, 1);

    // Serialized as `<relation>_count`.
    let json = serde_json::to_value(
        Author::query()
            .with_count(Author::books)
            .filter(Author::name.eq("Ann"))
            .first()
            .on(db)
            .await?
            .expect("ann"),
    )
    .expect("serialize");
    assert_eq!(json["books_count"], 2);
    assert_eq!(json["name"], "Ann");

    // No rows: no count statement.
    seen.lock().unwrap().clear();
    let none = Author::query()
        .with_count(Author::books)
        .filter(Author::name.eq("Nobody"))
        .all()
        .on(db)
        .await?;
    assert!(none.is_empty());
    assert_eq!(seen.lock().unwrap().len(), 1);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE wc_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE wc_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL, kind TEXT NOT NULL)",
            "CREATE TABLE wc_reviews (id INTEGER PRIMARY KEY AUTOINCREMENT, book_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_with_count: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS wc_reviews",
            "DROP TABLE IF EXISTS wc_books",
            "DROP TABLE IF EXISTS wc_authors",
            "CREATE TABLE wc_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE wc_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL, kind text NOT NULL)",
            "CREATE TABLE wc_reviews (id bigserial PRIMARY KEY, book_id bigint NOT NULL)",
        ],
    )
    .await?;
    for table in ["wc_reviews", "wc_books", "wc_authors"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
