//! The `strict_loading` option of one association, Rails `has_many :x, strict_loading: true`:
//! `Association#violates_strict_loading?` answers `reflection.strict_loading?` when the option is given, so
//! the lazy read of that association is refused whatever the owner says, while a preload still reads and
//! the rows it reads are not marked. SQLite always, Postgres when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;

#[model(table_name = "xi_sa_authors")]
#[has_many(books: Book, strict_loading)]
#[has_many(notes: Note)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "xi_sa_books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "xi_sa_notes")]
#[belongs_to(author: Author)]
pub struct Note {
    pub id: Id<Note>,
    pub author_id: Id<Author>,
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
    Note::new()
        .set(Note::author_id, ann.id)
        .create()
        .on(db)
        .await?;

    let plain = Author::find(ann.id).on(db).await?;
    assert!(!plain.is_strict_loading());
    // The lazy read of the declared association is refused on a record that is not strict.
    let refused = plain.related(Author::books).all().on(db).await;
    assert!(
        matches!(
            refused,
            Err(Error::StrictLoading {
                model: "Author",
                association: "books",
                ..
            })
        ),
        "{refused:?}"
    );
    assert!(matches!(
        plain.related_unscoped(Author::books).all().on(db).await,
        Err(Error::StrictLoading { .. })
    ));
    // A count loads no rows, so Rails lets it through.
    let unscoped = plain.related_unscoped(Author::books).count().on(db).await?;
    assert_eq!(unscoped, plain.related(Author::books).count().on(db).await?);
    // Another association of the same record reads.
    assert_eq!(plain.related(Author::notes).count().on(db).await?, 1);

    // A preload reads it, and the rows are not marked: they read their own associations.
    let authors = Author::query()
        .includes(Author::books)
        .includes(Author::notes)
        .all()
        .on(db)
        .await?;
    assert_eq!(authors[0].books().len(), 1);
    assert!(!authors[0].books()[0].is_strict_loading());
    assert!(!authors[0].is_strict_loading());
    assert_eq!(
        authors[0].books()[0]
            .related(Book::author)
            .sole()
            .on(db)
            .await?
            .name,
        "Ann"
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE xi_sa_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE xi_sa_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
            "CREATE TABLE xi_sa_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xi_strict_assoc_option: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS xi_sa_notes",
            "DROP TABLE IF EXISTS xi_sa_books",
            "DROP TABLE IF EXISTS xi_sa_authors",
            "CREATE TABLE xi_sa_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE xi_sa_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
            "CREATE TABLE xi_sa_notes (id bigserial PRIMARY KEY, author_id bigint NOT NULL)",
        ],
    )
    .await?;
    for table in ["xi_sa_notes", "xi_sa_books", "xi_sa_authors"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
