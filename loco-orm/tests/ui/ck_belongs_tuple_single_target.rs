use loco_orm::prelude::*;

// `Cpk::BrokenBookWithNonCpkOrder belongs_to :order` over `[:shop_id, :order_id]` against an order
// with a single-column key: the foreign key names more columns than the key has.
#[model(table_name = "ui_orders")]
pub struct Order {
    pub id: Id<Order>,
}

#[model(table_name = "ui_items")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: i64,
    pub order_id: i64,
}

fn main() {}
