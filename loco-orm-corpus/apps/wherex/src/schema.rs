//! Wherex (XF, D2508): authors, books (nullable year and label, a text enum), reviews and loans.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateWherex;

impl Change for CreateWherex {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("books", |t| {
            t.id();
            t.integer("author_id");
            t.string("title").limit(20);
            t.integer("year").null();
            t.string("status").limit(10);
            t.string("label").limit(10).null();
        });
        s.create_table("reviews", |t| {
            t.id();
            t.integer("book_id");
            t.integer("rating");
        });
        s.create_table("loans", |t| {
            t.id();
            t.integer("book_id");
            t.string("member").limit(10);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000021, "create_wherex", CreateWherex),
    )
    .up()
    .await
    .expect("migrate");
}

/// `enum :status, { draft: "draft", published: "published", archived: "archived" }`.
#[db_enum(text)]
pub enum Status {
    Draft,
    Published,
    Archived,
}

#[model]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
#[has_many(loans: Loan)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub year: Option<i32>,
    pub status: Status,
    pub label: Option<String>,
}

#[model]
#[belongs_to(book: Book)]
pub struct Review {
    pub id: Id<Review>,
    pub book_id: Id<Book>,
    pub rating: i32,
}

#[model]
#[belongs_to(book: Book)]
pub struct Loan {
    pub id: Id<Loan>,
    pub book_id: Id<Book>,
    pub member: String,
}
