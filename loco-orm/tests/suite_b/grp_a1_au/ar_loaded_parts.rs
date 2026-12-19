//! `With::into_parts` (D1315): a loaded record comes apart into the row and what was loaded with
//! it, owned, in the order of the `includes(..)` calls. SQLite always, Postgres when `ORM_PG_URL` is
//! set. Guide `associations.md` §8.3.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "arp_authors")]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "arp_books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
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
    Book::new()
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

    let loaded = Author::query().includes(Author::books).all().on(db).await?;
    let first = loaded.into_iter().next().expect("one author");
    let (author, (books, ())) = first.into_parts();
    assert_eq!(author.name, "Ann");
    let mut titles: Vec<String> = books.into_iter().map(|b| b.title).collect();
    titles.sort();
    assert_eq!(titles, ["One", "Two"]);

    let loaded = Book::query()
        .includes(Book::author)
        .order(Book::id)
        .all()
        .on(db)
        .await?;
    let (book, (owner, ())) = loaded.into_iter().next().expect("a book").into_parts();
    assert_eq!(book.title, "One");
    assert_eq!(owner.name, "Ann");
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE arp_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE arp_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_loaded_parts: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS arp_books",
            "DROP TABLE IF EXISTS arp_authors",
            "CREATE TABLE arp_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE arp_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
        ],
    )
    .await?;
    raw::execute("DROP TABLE arp_books").run().on(&db).await?;
    raw::execute("DROP TABLE arp_authors").run().on(&db).await?;
    Ok(())
}
