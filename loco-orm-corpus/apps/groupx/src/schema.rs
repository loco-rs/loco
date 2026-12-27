//! Groupx (XF, D2510): authors, books and sales to group over.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateGroupx;

impl Change for CreateGroupx {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("books", |t| {
            t.id();
            t.integer("author_id");
            t.string("title").limit(20);
            t.decimal("price", 10, 2);
            t.integer("pages");
            t.integer("year").null();
            t.string("genre").limit(10);
        });
        s.create_table("sales", |t| {
            t.id();
            t.integer("book_id");
            t.integer("qty");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000023, "create_groupx", CreateGroupx),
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
#[has_many(sales: Sale)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Id<Author>,
    pub title: String,
    #[column(decimal(10, 2))]
    pub price: Decimal,
    pub pages: i32,
    pub year: Option<i32>,
    pub genre: String,
}

#[model]
#[belongs_to(book: Book)]
pub struct Sale {
    pub id: Id<Sale>,
    pub book_id: Id<Book>,
    pub qty: i32,
}
