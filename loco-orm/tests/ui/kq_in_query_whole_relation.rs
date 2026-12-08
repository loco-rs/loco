use loco_orm::prelude::*;

// `Cpk::Order.where(id: Cpk::Order.where(..))`: Rails raises "Cannot map composite primary key to a
// single column". `in_query` takes a one-column select, never a whole relation.
#[model(table = "ui_orders", key = (shop_id, id))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

fn main() {
    let subquery = Order::query().filter(Order::shop_id.eq(1));
    Order::query().filter(Order::id.in_query(subquery));
}
