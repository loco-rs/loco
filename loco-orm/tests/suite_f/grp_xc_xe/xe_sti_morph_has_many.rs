//! `has_many(.., as = field)` on a single-table-inheritance subtype (unit XE, D1836). Rails `book.reviews`
//! on `class Book < Product` with `has_many :reviews, as: :reviewable` on `Product` asks for
//! `reviewable_type = 'Product'` (`polymorphic_name` is the `base_class` name). `sti(.., base = Product)` says so.
//! The corpus app `catalog` runs the same shape against `ActiveRecord`. SQLite always, Postgres when `ORM_PG_URL` is set.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use loco_orm::prelude::*;
use loco_orm::raw;

#[db_enum]
pub enum Kind {
    #[stored("Media")]
    Media,
    #[stored("Book")]
    Book,
}

#[model(table_name = "xe_sm_products", sti(column = kind))]
#[has_many(notes: Note, as = noteable)]
pub struct Product {
    pub id: Id<Product>,
    pub name: String,
    pub kind: Option<Kind>,
}

#[model(table_name = "xe_sm_products", sti(column = kind, kinds = [Kind::Media, Kind::Book], base = Product))]
#[has_many(notes: Note, as = noteable)]
pub struct Media {
    pub id: Id<Media>,
    pub name: String,
    pub kind: Kind,
}

#[model(table_name = "xe_sm_products", sti(column = kind, kinds = [Kind::Book], base = Product))]
#[has_many(notes: Note, as = noteable)]
pub struct Book {
    pub id: Id<Book>,
    pub name: String,
    pub kind: Kind,
}

#[model(table_name = "xe_sm_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Product)]
    pub noteable: NoteNoteable,
    pub body: String,
}

const SQLITE_DDL: [&str; 2] = [
    "CREATE TABLE xe_sm_products (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, kind TEXT)",
    "CREATE TABLE xe_sm_notes (id INTEGER PRIMARY KEY AUTOINCREMENT, noteable_type TEXT NOT NULL, noteable_id INTEGER NOT NULL, body TEXT NOT NULL)",
];

const POSTGRES_DDL: [&str; 4] = [
    "DROP TABLE IF EXISTS xe_sm_products",
    "DROP TABLE IF EXISTS xe_sm_notes",
    "CREATE TABLE xe_sm_products (id bigserial PRIMARY KEY, name text NOT NULL, kind text)",
    "CREATE TABLE xe_sm_notes (id bigserial PRIMARY KEY, noteable_type text NOT NULL, noteable_id bigint NOT NULL, body text NOT NULL)",
];

type Log = Arc<Mutex<Vec<String>>>;

fn record(db: &Db) -> Log {
    let log: Log = Arc::default();
    let sink = log.clone();
    db.on_statement(move |e| {
        if !e.is_transaction_control() {
            sink.lock().unwrap().push(e.sql().to_owned());
        }
    });
    log
}

async fn run(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    let base = Product::new()
        .set(Product::name, "Gift card")
        .create()
        .on(db)
        .await?;
    let media = Media::new()
        .set(Media::name, "Mixtape")
        .create()
        .on(db)
        .await?;
    let book = Book::new().set(Book::name, "Dune").create().on(db).await?;
    // The notes reference the base class, whatever the row's kind: `noteable_type = 'Product'`.
    for (product, body) in [
        (base.id, "on base"),
        (Id::new(media.id.into_inner()), "on media"),
    ] {
        Note::new()
            .set(Note::noteable, product)
            .set(Note::body, body)
            .create()
            .on(db)
            .await?;
    }
    for body in ["first", "second"] {
        Note::new()
            .set(Note::noteable, Id::<Product>::new(book.id.into_inner()))
            .set(Note::body, body)
            .create()
            .on(db)
            .await?;
    }

    let log = record(db);
    // Book.find(3).reviews: the subtype reads the notes of its row, by the base class name.
    let bodies: Vec<String> = book
        .related(Book::notes)
        .order(Note::id)
        .select(Note::body)
        .all()
        .on(db)
        .await?;
    assert_eq!(bodies, ["first", "second"]);
    let sql = std::mem::take(&mut *log.lock().unwrap());
    assert_eq!(sql.len(), 1, "{sql:?}");
    assert!(sql[0].contains("noteable_type"), "{sql:?}");
    // a Media sees only its own notes, the one the base class does not share
    let media_notes: Vec<String> = media
        .related(Media::notes)
        .select(Note::body)
        .all()
        .on(db)
        .await?;
    assert_eq!(media_notes, ["on media"]);

    // Preload and join through the subtype relation.
    let loaded = Book::query().includes(Book::notes).all().on(db).await?;
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].notes().len(), 2);
    let with_notes = Media::query()
        .joins(Media::notes)
        .distinct()
        .count()
        .on(db)
        .await?;
    assert_eq!(with_notes, 2);
    let without = Media::filter(Media::notes.missing()).count().on(db).await?;
    assert_eq!(without, 0);
    let just_base = Product::filter(Product::notes.missing())
        .count()
        .on(db)
        .await?;
    assert_eq!(just_base, 0);
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    run(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("xe_sti_morph_has_many: ORM_PG_URL is not set; the Postgres run is skipped");
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    run(&db, &POSTGRES_DDL).await?;
    for table in ["xe_sm_notes", "xe_sm_products"] {
        raw::execute(&format!("DROP TABLE {table}"))
            .run()
            .on(&db)
            .await?;
    }
    Ok(())
}
