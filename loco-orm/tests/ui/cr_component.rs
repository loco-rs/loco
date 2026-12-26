use loco_orm::prelude::*;

#[model(table_name = "ui_orders", primary_key = (shop_id, id))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

// `order_id` is text, the key's second component is an integer.
#[model(table_name = "ui_items")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: i64,
    pub order_id: String,
}

fn main() {}
