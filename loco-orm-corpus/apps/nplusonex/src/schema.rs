//! Migrations and models for the nplusonex app, written from the guide.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;
impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(32);
        });
        s.create_table("books", |t| {
            t.id();
            t.references("author_id", "authors");
            t.string("title").limit(32);
        });
        s.create_table("reviews", |t| {
            t.id();
            t.references("book_id", "books");
            t.string("body").limit(32);
        });
        s.create_table("tags", |t| {
            t.id();
            t.string("label").limit(32);
        });
    }
}

pub async fn migrate(db: &Db) {
    let all = Migrations::new().add(20260101000001, "create_nplusonex", CreateTables);
    Migrator::new(db, all).up().await.expect("migrate");
}

#[model]
#[has_many(books: Book)]
#[has_many(strict_books: Book, foreign_key = author_id, strict_loading)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model]
#[belongs_to(author: Author)]
#[has_many(reviews: Review)]
pub struct Book {
    pub id: Id<Book>,
    pub title: String,
}

#[model]
#[belongs_to(book: Book)]
pub struct Review {
    pub id: Id<Review>,
    pub body: String,
}

/// `self.strict_loading_by_default = true`
#[model(strict_loading_by_default)]
pub struct Tag {
    pub id: Id<Tag>,
    pub label: String,
}

/// `self.strict_loading_by_default = true; self.strict_loading_mode = :n_plus_one_only`, over the
/// `authors` table (D2114).
#[model(
    table_name = "authors",
    strict_loading_by_default,
    strict_loading_mode = "n_plus_one_only"
)]
#[has_many(books: Book, foreign_key = author_id)]
pub struct Mentor {
    pub id: Id<Mentor>,
    pub name: String,
}
