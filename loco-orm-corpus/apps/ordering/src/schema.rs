//! Ordering (D1892): authors and books, for the order clause.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateOrdering;

impl Change for CreateOrdering {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("books", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(20);
            t.string("format").limit(20).null();
            t.integer("rating").null();
            t.string("status").limit(20);
            t.integer("position");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_ordering", CreateOrdering),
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

#[model(implicit_order_column = [position])]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    pub format: Option<String>,
    pub rating: Option<i32>,
    pub status: String,
    pub position: i32,
}

/// A table with no key and no implicit order: `reverse_order` has nothing to fall back on.
#[model(table_name = "books", primary_key = none)]
pub struct Loose {
    pub title: String,
}
