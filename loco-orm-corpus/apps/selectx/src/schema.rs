//! Selectx (XF, D2507): authors and their books, plus a shape model that names select-list aliases.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateSelectx;

impl Change for CreateSelectx {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
            t.integer("born");
        });
        s.create_table("books", |t| {
            t.id();
            t.integer("author_id");
            t.string("title").limit(20);
            t.decimal("price", 10, 2);
            t.integer("pages");
            t.string("label").limit(10).null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000020, "create_selectx", CreateSelectx),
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
    pub born: i32,
}

#[model]
#[belongs_to(author: Author)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    #[column(decimal(10, 2))]
    pub price: Decimal,
    pub pages: i32,
    pub label: Option<String>,
}

/// A shape model: nothing is stored in it; its columns are the names of select-list aliases.
#[model(table_name = "sx_lines")]
pub struct Line {
    #[primary_key]
    pub book_id: Id<Book>,
    pub total: Decimal,
    pub shout: String,
    pub n: i64,
    pub pages_sum: i64,
}
