//! Cpkx2 (XJ, D2904): a three-column key, a through over composite keys, writes through composite foreign keys.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCpkx2;

impl Change for CreateCpkx2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("orders", |t| {
            t.big_integer("shop_id");
            t.big_integer("id");
            t.string("status").limit(10);
            t.integer("total");
            t.primary_key(&["shop_id", "id"][..]);
        });
        s.create_table("books", |t| {
            t.big_integer("author_id");
            t.big_integer("id");
            t.string("title").limit(20);
            t.big_integer("shop_id");
            t.big_integer("order_id");
            t.primary_key(&["author_id", "id"][..]);
            t.index(&["shop_id", "order_id"][..]);
        });
        s.create_table("tickets", |t| {
            t.big_integer("region_id");
            t.big_integer("shop_id");
            t.big_integer("id");
            t.string("status").limit(10);
            t.integer("qty");
            t.primary_key(&["region_id", "shop_id", "id"][..]);
        });
        s.create_table("reviews", |t| {
            t.id();
            t.big_integer("author_id");
            t.big_integer("book_id");
            t.integer("stars");
            t.index(&["author_id", "book_id"][..]);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261211000004, "create_cpkx2", CreateCpkx2),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "orders", primary_key = (shop_id, id))]
#[has_many(books: Book, foreign_key = (shop_id, order_id), dependent = delete_all)]
#[has_many(reviews: Review, through = books, source = reviews)]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
    pub status: String,
    pub total: i32,
}

#[model(table_name = "books", primary_key = (author_id, id))]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
#[has_many(reviews: Review, foreign_key = (author_id, book_id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
    pub shop_id: i64,
    pub order_id: i64,
}

#[model(table_name = "tickets", primary_key = (region_id, shop_id, id))]
pub struct Ticket {
    pub region_id: i64,
    pub shop_id: i64,
    pub id: i64,
    pub status: String,
    pub qty: i32,
}

#[model(table_name = "reviews")]
#[belongs_to(book: Book, foreign_key = (author_id, book_id))]
pub struct Review {
    pub id: Id<Review>,
    pub author_id: i64,
    pub book_id: i64,
    pub stars: i32,
}
