//! Migrations and models for the `collections` corpus app (has_many collection API, counts,
//! has_many through, replace/reset, extensions).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCollections;

impl Change for CreateCollections {
    fn change(&self, s: &mut Schema) {
        s.create_table("shelves", |t| {
            t.id();
            t.string("name").limit(32);
            t.unique("name");
        });
        s.create_table("books", |t| {
            t.id();
            t.big_integer("shelf_id").null();
            t.string("title").limit(32);
            t.integer("pages");
            t.foreign_key("shelf_id", "shelves", "id");
            t.check("chk_books_pages", "pages >= 0");
        });
        s.create_table("readers", |t| {
            t.id();
            t.string("name").limit(32);
        });
        s.create_table("loans", |t| {
            t.id();
            t.big_integer("book_id");
            t.big_integer("reader_id");
            t.foreign_key("book_id", "books", "id");
            t.foreign_key("reader_id", "readers", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_collections", CreateCollections),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(books: Book)]
pub struct Shelf {
    pub id: Id<Shelf>,
    pub name: String,
}

#[model]
#[belongs_to(shelf: Shelf)]
#[has_many(loans: Loan)]
#[has_many(readers: Reader, through = loans, source = reader)]
pub struct Book {
    pub id: Id<Book>,
    pub shelf_id: Option<Id<Shelf>>,
    pub title: String,
    pub pages: i32,
}

#[model]
#[has_many(loans: Loan)]
pub struct Reader {
    pub id: Id<Reader>,
    pub name: String,
}

#[model]
#[belongs_to(book: Book)]
#[belongs_to(reader: Reader)]
pub struct Loan {
    pub id: Id<Loan>,
    pub book_id: Id<Book>,
    pub reader_id: Id<Reader>,
}
