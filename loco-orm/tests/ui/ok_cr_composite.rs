use loco_orm::prelude::*;

#[model(table_name = "ui_orders", primary_key = (shop_id, id))]
#[has_many(items: Item, foreign_key = (shop_id, order_id))]
#[has_one(receipt: Receipt, foreign_key = (shop_id, order_id))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

#[model(table_name = "ui_items")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
pub struct Item {
    pub id: Id<Item>,
    pub shop_id: Option<i64>,
    pub order_id: Option<i64>,
}

#[model(table_name = "ui_receipts")]
#[belongs_to(order: Order, foreign_key = (shop_id, order_id))]
pub struct Receipt {
    pub id: Id<Receipt>,
    pub shop_id: i64,
    pub order_id: i64,
}

fn main() {}
