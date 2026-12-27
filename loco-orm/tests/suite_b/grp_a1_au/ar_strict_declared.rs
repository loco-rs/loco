//! Declaration-level `strict_loading`: `#[has_many(x: T, strict_loading)]` and
//! `#[model(strict_loading_by_default)]`. SQLite always, Postgres when `ORM_PG_URL` is set.
//! Guide `querying.md` §353.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::StrictLoadingAction;

#[model(table_name = "sd_authors")]
#[has_many(books: Book, strict_loading)]
#[has_many(notes: Note)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model(table_name = "sd_books")]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
}

#[model(table_name = "sd_notes")]
#[belongs_to(author: Author)]
pub struct Note {
    pub id: Id<Note>,
    pub author_id: Id<Author>,
}

#[model(table_name = "sd_tags", strict_loading_by_default)]
pub struct Tag {
    pub id: Id<Tag>,
    pub label: String,
}

/// Strict by default, with an association that opts out (Rails `belongs_to :x, strict_loading: false`).
#[model(table_name = "sd_memos", strict_loading_by_default)]
#[belongs_to(author: Author, strict_loading = false)]
pub struct Memo {
    pub id: Id<Memo>,
    pub author_id: Id<Author>,
}

fn capture(db: &Db) -> Arc<Mutex<Vec<String>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    db.on_statement(move |event| sink.lock().unwrap().push(event.sql().to_owned()));
    seen
}

#[test]
fn the_error_says_what_to_do() {
    let error = Error::StrictLoading {
        model: "Author",
        association: "books",
        target: "Book",
    };
    assert_eq!(
        error.to_string(),
        "`Author` is marked for strict_loading. The Book association named `:books` cannot be \
         lazily loaded. Load it with the records: add `.preload(Author::books)` to the query."
    );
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
    Tag::new().set(Tag::label, "a").create().on(db).await?;
    let seen = capture(db);

    // Relation-level (Rails `Association#violates_strict_loading?`: `reflection.strict_loading?`
    // decides for the association itself): a preload still reads, and its rows are not marked.
    let authors = Author::query()
        .includes(Author::books)
        .includes(Author::notes)
        .all()
        .on(db)
        .await?;
    assert!(!authors[0].is_strict_loading());
    let book = &authors[0].books()[0];
    assert!(!book.is_strict_loading());
    assert!(book.related(Book::author).sole().on(db).await.is_ok());
    let note = &authors[0].notes()[0];
    assert!(!note.is_strict_loading());
    assert!(note.related(Note::author).sole().on(db).await.is_ok());

    // An `eager_load` joins the rows and marks them (Rails `join_dependency.rb`: `model.strict_loading! if
    // node.strict_loading?`); the owner and the undeclared `notes` stay plain.
    let authors = Author::query()
        .eager_load(Author::books)
        .eager_load(Author::notes)
        .all()
        .on(db)
        .await?;
    assert!(!authors[0].is_strict_loading());
    assert!(authors[0].books().iter().all(LoadedBook::is_strict_loading));
    assert!(authors[0].notes().iter().all(|n| !n.is_strict_loading()));

    // Relation-level, lazy path: reading the declared relation of a plain record is refused and sends
    // no statement; the undeclared relation reads as usual.
    let ann_row = Author::query().find(ann.id).on(db).await?;
    seen.lock().unwrap().clear();
    let error = ann_row
        .related(Author::books)
        .all()
        .on(db)
        .await
        .unwrap_err();
    assert!(is_violation(&error, "Author", "books"), "{error:?}");
    assert!(seen.lock().unwrap().is_empty());
    let notes = ann_row.related(Author::notes).all().on(db).await?;
    assert!(!notes[0].is_strict_loading());
    assert_eq!(seen.lock().unwrap().len(), 1);

    // `strict_loading = false` on the association wins over the model's default.
    let memo = Memo::new()
        .set(Memo::author_id, ann.id)
        .create()
        .on(db)
        .await?;
    assert!(memo.is_strict_loading());
    assert!(memo.related(Memo::author).sole().on(db).await.is_ok());
    // The mode predicates: `all` is the default, `n_plus_one_only` is a form of the record.
    assert!(memo.is_strict_loading_all() && !memo.is_strict_loading_n_plus_one_only());
    let np = ann_row.clone().strict_loading_n_plus_one();
    assert!(np.is_strict_loading_n_plus_one_only() && !np.is_strict_loading_all());
    // The log action reports the text Rails writes.
    let logged = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = logged.clone();
    db.on_strict_loading_violation(move |e| sink.lock().unwrap().push(e.message()));
    db.set_action_on_strict_loading_violation(StrictLoadingAction::Log);
    assert_eq!(
        db.action_on_strict_loading_violation(),
        StrictLoadingAction::Log
    );
    ann_row
        .clone()
        .strict_loading()
        .related(Author::notes)
        .all()
        .on(db)
        .await?;
    assert_eq!(
        logged.lock().unwrap().as_slice(),
        ["`Author` is marked for strict_loading. The Note association named `:notes` cannot be lazily loaded."]
    );
    db.set_action_on_strict_loading_violation(StrictLoadingAction::Raise);

    // Model-level: every row of Tag is strict, however it was loaded.
    let tags = Tag::query().all().on(db).await?;
    assert!(tags[0].is_strict_loading());
    let found = Tag::query().find(tags[0].id).on(db).await?;
    assert!(found.is_strict_loading());
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(
        &db,
        &[
            "CREATE TABLE sd_authors (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)",
            "CREATE TABLE sd_books (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL, title TEXT NOT NULL)",
            "CREATE TABLE sd_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL)",
            "CREATE TABLE sd_tags (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL)",
            "CREATE TABLE sd_memos (id INTEGER PRIMARY KEY AUTOINCREMENT, author_id INTEGER NOT NULL)",
        ],
    )
    .await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("ar_strict_declared: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(
        &db,
        &[
            "DROP TABLE IF EXISTS sd_memos",
            "DROP TABLE IF EXISTS sd_tags",
            "DROP TABLE IF EXISTS sd_notes",
            "DROP TABLE IF EXISTS sd_books",
            "DROP TABLE IF EXISTS sd_authors",
            "CREATE TABLE sd_authors (id bigserial PRIMARY KEY, name text NOT NULL)",
            "CREATE TABLE sd_books (id bigserial PRIMARY KEY, author_id bigint NOT NULL, title text NOT NULL)",
            "CREATE TABLE sd_notes (id bigserial PRIMARY KEY, author_id bigint NOT NULL)",
            "CREATE TABLE sd_tags (id bigserial PRIMARY KEY, label text NOT NULL)",
            "CREATE TABLE sd_memos (id bigserial PRIMARY KEY, author_id bigint NOT NULL)",
        ],
    )
    .await?;
    for table in ["sd_tags", "sd_notes", "sd_books", "sd_authors"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
