//! Unit B2 (D184): a delete that runs dependents inside an open transaction is atomic: a
//! halted or failed dependent takes the owner's own `DELETE` back (Rails' `destroy` returns
//! false and leaves every row as it was). Runs on SQLite always and on Postgres when
//! `ORM_PG_URL` is set. `docs/guide/querying.md` §86 is `guide_halting_dependent_page`.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use loco_orm::prelude::*;
use loco_orm::{raw, ConnectOptions, FixedClock};

async fn connect(url: &str) -> Result<Db> {
    let at = "2026-01-01T00:00:00Z".parse().unwrap();
    Db::connect_with(ConnectOptions::new(url).clock(FixedClock(at))).await
}

/// An author whose destroy halts (`before_destroy { throw :abort }`).
#[model(table_name = "b2_authors", callbacks)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

impl Callbacks for Author {
    fn before_destroy(&self) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Delete))
    }
}

/// An author whose delete fails with an error that is not a halt.
#[model(table_name = "b2_authors", callbacks)]
pub struct BrokenAuthor {
    pub id: Id<BrokenAuthor>,
    pub name: String,
}

impl Callbacks for BrokenAuthor {
    fn before_destroy(&self) -> Result<()> {
        Err(Error::not_found("BrokenAuthor"))
    }
}

/// `belongs_to :author, dependent: :destroy` over an author that fails.
#[model(table_name = "b2_books")]
#[belongs_to(author: BrokenAuthor, dependent = delete)]
pub struct BrokenBook {
    pub id: Id<BrokenBook>,
    pub author_id: Id<BrokenAuthor>,
}

/// `belongs_to :author, dependent: :destroy` over an author that deletes.
#[model(table_name = "b2_books")]
#[belongs_to(author: PlainAuthor, dependent = delete)]
pub struct PlainBook {
    pub id: Id<PlainBook>,
    pub author_id: Id<PlainAuthor>,
}

#[model(table_name = "b2_authors")]
pub struct PlainAuthor {
    pub id: Id<PlainAuthor>,
    pub name: String,
}

/// `belongs_to :author, dependent: :destroy`.
#[model(table_name = "b2_books")]
#[belongs_to(author: Author, dependent = delete)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE b2_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
    "CREATE TABLE b2_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS b2_books",
    "DROP TABLE IF EXISTS b2_authors",
    "CREATE TABLE b2_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
    "CREATE TABLE b2_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL)",
];

/// `book.destroy` over an author that halts: the delete answers `aborted`, and the book is
/// still there; the transaction goes on. A dependent that fails with another error does the
/// same; one that succeeds takes both rows; a nested transaction block takes back only its own.
async fn guide_halting_dependent_page(db: &Db) -> Result<()> {
    db.transaction(async |tx| {
        let author = Author::new()
            .set(Author::name, "Test")
            .create()
            .on(tx)
            .await?;
        let book = Book::new()
            .set(Book::author_id, author.id)
            .create()
            .on(tx)
            .await?;
        let halted = book.destroy().on(tx).await.unwrap_err();
        assert_eq!(halted.label(), "aborted");
        assert_eq!(Book::query().count().on(tx).await?, 1);
        assert_eq!(Author::query().count().on(tx).await?, 1);

        // Not a halt: any error from a dependent takes the owner's delete back.
        let broken = BrokenAuthor::new()
            .set(BrokenAuthor::name, "Broken")
            .create()
            .on(tx)
            .await?;
        let book = BrokenBook::new()
            .set(BrokenBook::author_id, broken.id)
            .create()
            .on(tx)
            .await?;
        let failed = book.destroy().on(tx).await.unwrap_err();
        assert_eq!(failed.label(), "not_found");
        assert_eq!(BrokenBook::query().count().on(tx).await?, 2);

        // The success path: both rows go.
        let plain = PlainAuthor::new()
            .set(PlainAuthor::name, "Plain")
            .create()
            .on(tx)
            .await?;
        let book = PlainBook::new()
            .set(PlainBook::author_id, plain.id)
            .create()
            .on(tx)
            .await?;
        book.destroy().on(tx).await?;
        assert_eq!(PlainBook::query().count().on(tx).await?, 2);
        assert_eq!(PlainAuthor::query().count().on(tx).await?, 2);
        Ok::<_, Error>(())
    })
    .await?;

    // A nested block: the inner delete halts inside its own savepoint, the outer rows stay.
    db.transaction(async |tx| {
        let author = Author::new()
            .set(Author::name, "Nested")
            .create()
            .on(tx)
            .await?;
        let book = Book::new()
            .set(Book::author_id, author.id)
            .create()
            .on(tx)
            .await?;
        let before = Book::query().count().on(tx).await?;
        tx.transaction(async |inner| {
            let halted = book.destroy().on(inner).await.unwrap_err();
            assert_eq!(halted.label(), "aborted");
            Ok::<_, Error>(())
        })
        .await?;
        assert_eq!(Book::query().count().on(tx).await?, before);
        Ok::<_, Error>(())
    })
    .await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_halting_dependent_page(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("b2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run().on(&db).await?;
    }
    guide_halting_dependent_page(&db).await
}
