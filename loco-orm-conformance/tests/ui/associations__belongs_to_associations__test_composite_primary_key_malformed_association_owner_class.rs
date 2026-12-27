// belongs_to_associations_test.rb:1900. `Cpk::BrokenBookWithNonCpkOrder belongs_to :order, foreign_key: [:shop_id, :order_id]`
// reaches an order whose primary key is the single column `id`: Rails raises CompositePrimaryKeyMismatchError on save. A
// composite foreign key to a single-column target is a type error at compile time.

use loco_orm::prelude::*;

#[model(table_name = "cpk_orders")]
pub struct NonCpkOrder {
    pub id: Id<NonCpkOrder>,
}

#[model(table_name = "cpk_books")]
#[belongs_to(order: NonCpkOrder, foreign_key = (shop_id, order_id))]
pub struct BrokenBookWithNonCpkOrder {
    pub id: Id<BrokenBookWithNonCpkOrder>,
    pub shop_id: Option<i32>,
    pub order_id: Option<i64>,
}

fn main() {}
