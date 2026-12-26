use loco_orm::prelude::*;

// `Cpk::BrokenOrder has_one :book` / `BrokenOrderWithNonCpkBooks has_one :book`: the default
// one-column foreign key over a two-column key.
#[model(table_name = "ui_orders", primary_key = (shop_id, id))]
#[has_one(item: Item, foreign_key = order_id)]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

#[model(table_name = "ui_items")]
pub struct Item {
    pub id: Id<Item>,
    pub order_id: i64,
}

fn main() {}
