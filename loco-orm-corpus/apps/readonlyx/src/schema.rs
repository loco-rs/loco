//! Migrations and models for the `readonlyx` corpus app (readonly rows and relations,
//! strict_loading, refused writes).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateReadonlyx;

impl Change for CreateReadonlyx {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(32);
        });
        s.create_table("books", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(32);
            t.integer("qty").default(0);
            t.foreign_key("author_id", "authors", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_readonlyx", CreateReadonlyx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(books: Book)]
#[has_many(frozen_books: Book, foreign_key = author_id, readonly)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    #[column(default)]
    pub qty: i32,
}
