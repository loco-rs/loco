// belongs_to_associations_test.rb:1888. `Cpk::BrokenBook belongs_to :order` reaches an order whose primary key is
// ["shop_id", "status"] through the one column `order_id`: Rails raises CompositePrimaryKeyMismatchError on save. A
// relation's key is the target's key, so a scalar foreign key to a composite-key target is a type error at compile time.

use loco_orm::prelude::*;

#[model(table_name = "cpk_orders", primary_key = (shop_id, status))]
pub struct SpecialOrder {
    pub shop_id: i32,
    pub status: i32,
}

#[model(table_name = "cpk_books")]
#[belongs_to(order: SpecialOrder, foreign_key = order_id)]
pub struct BrokenBook {
    pub id: Id<BrokenBook>,
    pub order_id: Option<i64>,
}

fn main() {}
