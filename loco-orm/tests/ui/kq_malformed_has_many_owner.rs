use loco_orm::prelude::*;

// `Cpk::BrokenOrderWithNonCpkBooks has_many :books`: the foreign key names one more column than the
// owner's key holds.
#[model(table = "ui_orders", key = (shop_id, id))]
#[has_many(books: Book, foreign_key = (shop_id, order_id, extra))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

#[model(table = "ui_books")]
pub struct Book {
    pub id: Id<Book>,
    pub shop_id: i64,
    pub order_id: i64,
    pub extra: i64,
}

fn main() {}
