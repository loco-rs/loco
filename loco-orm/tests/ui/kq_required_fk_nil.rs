use loco_orm::prelude::*;

// `Cpk::BookWithRequiredOrder.new(shop_id: nil, order_id: nil).valid?`: a required `belongs_to` has
// non-nullable foreign key fields, so a NULL one cannot be written.
#[model(table = "ui_orders", key = (shop_id, id))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

#[model(table = "ui_books")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
pub struct Book {
    pub id: Id<Book>,
    pub shop_id: i64,
    pub order_id: i64,
}

fn main() {
    Book::new().shop_id(None::<i64>);
}
