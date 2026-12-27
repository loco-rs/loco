use loco_orm::prelude::*;

#[model(table_name = "ui_orders", primary_key = (shop_id, id))]
pub struct Order {
    pub shop_id: i64,
    pub id: i64,
}

// `Cpk::Order.where(id: subquery)` with no select: Rails raises "Cannot map composite primary
// key to id"; a subquery of whole rows is not a select of one column.
fn probe() -> Query<Order> {
    Order::query().filter(Order::id.in_query(Order::query()))
}

fn main() {}
