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
#[model(table = "b2_authors", callbacks)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

impl Callbacks for Author {
    fn before_delete(&self) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Delete))
    }
}

/// `belongs_to :author, dependent: :destroy`.
#[model(table = "b2_books")]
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
/// still there; the transaction goes on.
async fn guide_halting_dependent_page(db: &Db) -> Result<()> {
    db.transaction(async |tx| {
        let author = Author::new().name("Test").create(tx).await?;
        let book = Book::new().author_id(author.id).create(tx).await?;
        let halted = book.delete(tx).await.unwrap_err();
        assert_eq!(halted.label(), "aborted");
        assert_eq!(Book::query().count(tx).await?, 1);
        assert_eq!(Author::query().count(tx).await?, 1);
        Ok::<_, Error>(())
    })
    .await
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = connect("sqlite::memory:").await?;
    for statement in SQLITE_DDL {
        raw::execute(statement).run(&db).await?;
    }
    guide_halting_dependent_page(&db).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("b2_features: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = connect(&url).await?;
    for statement in POSTGRES_DDL {
        raw::execute(statement).run(&db).await?;
    }
    guide_halting_dependent_page(&db).await
}
