//! Cpk (D1866): composite primary keys. Orders are keyed by (shop_id, id); books by (author_id, id)
//! and belong to an order over (shop_id, order_id); items have a plain key and `query_constraints`.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCpk;

impl Change for CreateCpk {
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
        s.create_table("items", |t| {
            t.id();
            t.big_integer("shop_id");
            t.string("name").limit(20);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_cpk", CreateCpk),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "orders", primary_key = (shop_id, id))]
#[has_many(books: Book, foreign_key = (shop_id, order_id), dependent = delete_all)]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
    pub status: String,
    pub total: i32,
}

#[model(table_name = "books", primary_key = (author_id, id))]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
    pub title: String,
    pub shop_id: i64,
    pub order_id: i64,
}

#[model(table_name = "items", query_constraints = (shop_id, id))]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: i64,
    pub name: String,
}
