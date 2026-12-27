// has_many_associations_test.rb:3241. `Cpk::BrokenOrder has_many :books` reads books by the one column `broken_order_id`, but
// the order's primary key is ["shop_id", "status"]: Rails raises CompositePrimaryKeyMismatchError on save. A relation's key is
// the owner's key, so a scalar foreign key against a composite-key owner is a type error at compile time.

use loco_orm::prelude::*;

#[model(table_name = "cpk_orders", primary_key = (shop_id, status))]
#[has_many(books: CpkBook, foreign_key = broken_order_id)]
pub struct BrokenOrder {
    pub shop_id: i32,
    pub status: i32,
}

#[model(table_name = "cpk_books")]
pub struct CpkBook {
    pub id: Id<CpkBook>,
    pub broken_order_id: Option<i64>,
}

fn main() {}
