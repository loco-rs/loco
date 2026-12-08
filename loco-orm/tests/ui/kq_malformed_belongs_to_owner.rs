use loco_orm::prelude::*;

// `Cpk::BrokenBookWithNonCpkOrder#order`: a two-column foreign key to an order keyed by `id` alone.
#[model(table = "ui_orders")]
pub struct Order {
    pub id: Id<Order>,
}

#[model(table = "ui_books")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
pub struct Book {
    pub id: Id<Book>,
    pub shop_id: i64,
    pub order_id: i64,
}

fn main() {}
