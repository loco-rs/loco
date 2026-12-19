use loco_orm::prelude::*;

// `Cpk::BrokenBook belongs_to :order` with `foreign_key: :order_id` against a two-column key:
// Rails raises CompositePrimaryKeyMismatchError at save, here the declaration does not compile.
#[model(table_name = "ui_orders", primary_key = (shop_id, id))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

#[model(table_name = "ui_items")]
#[belongs_to(order: Order, foreign_key = order_id)]
pub struct Item {
    pub id: Id<Item>,
    pub order_id: i64,
}

fn main() {}
