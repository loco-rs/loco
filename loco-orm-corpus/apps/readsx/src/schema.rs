//! Migrations and models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateReadsx;

impl Change for CreateReadsx {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(32);
            t.string("country").limit(8);
        });
        s.create_table("books", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(32);
            t.string("genre").limit(16);
            t.integer("pages");
            t.integer("price_cents");
            t.foreign_key("author_id", "authors", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_readsx", CreateReadsx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(books: Book)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub country: String,
}

#[model]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub genre: String,
    pub pages: i32,
    pub price_cents: i32,
}
