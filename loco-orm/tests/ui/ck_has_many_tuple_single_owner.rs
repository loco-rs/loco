use loco_orm::prelude::*;

// `Cpk::NonCpkOrder has_many :books` over `[:shop_id, :order_id]` with a one-column owner key.
#[model(table = "ui_orders")]
#[has_many(items: Item, foreign_key = (shop_id, order_id))]
pub struct Order {
    pub id: Id<Order>,
}

#[model(table = "ui_items")]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: i64,
    pub order_id: i64,
}

fn main() {}
