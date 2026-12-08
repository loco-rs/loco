use loco_orm::prelude::*;

// `Cpk::BrokenOrder has_many :books`: a composite-key owner with the foreign key left to be
// derived. A link over a composite key writes its foreign key as a tuple.
#[model(table = "ui_orders", key = (shop_id, id))]
#[has_many(books: Book)]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

#[model(table = "ui_books")]
pub struct Book {
    pub id: Id<Book>,
    pub order_id: i64,
}

fn main() {}
