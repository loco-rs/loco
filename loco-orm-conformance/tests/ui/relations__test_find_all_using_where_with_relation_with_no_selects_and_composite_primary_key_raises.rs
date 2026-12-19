// relations_test.rb:966 `Cpk::Order.where(id: subquery).to_a` with a subquery that selects no column: Rails raises ArgumentError
// ("Cannot map composite primary key ["shop_id", "id"] to id"). `in_query` takes a query that selects one column of the key's type;
// a query that selects whole rows is not one, so rustc rejects it.

use loco_orm::prelude::*;

#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
pub struct Order {
    pub shop_id: i32,
    pub id: i64,
}

fn read() {
    let subquery = Order::query();
    let _ = Order::filter(Order::id.in_query(subquery));
}

fn main() {}
