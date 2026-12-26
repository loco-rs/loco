//! Ordersx (XF, D2509): authors, books with nullable year and label, and a keyless log table.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateOrdersx;

impl Change for CreateOrdersx {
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
            t.string("label").limit(10).null();
        });
        s.create_table("logs", |t| {
            t.string("name").limit(20);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000022, "create_ordersx", CreateOrdersx),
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
}

#[model]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub year: Option<i32>,
    pub label: Option<String>,
}

#[model(table_name = "logs", primary_key = none)]
pub struct Log {
    pub name: String,
}
