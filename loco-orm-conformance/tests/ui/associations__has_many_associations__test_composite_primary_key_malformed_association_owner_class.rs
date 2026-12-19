// has_many_associations_test.rb:3253. `Cpk::BrokenOrderWithNonCpkBooks has_many :books` (books keyed by the single column `id`)
// reads them by `broken_order_with_non_cpk_books_id` against the order's ["shop_id", "status"] key: Rails raises
// CompositePrimaryKeyMismatchError on save. The scalar foreign key does not match the composite owner key at compile time.

use loco_orm::prelude::*;

#[model(table_name = "cpk_orders", primary_key = (shop_id, status))]
#[has_many(books: NonCpkBook, foreign_key = broken_order_with_non_cpk_books_id)]
pub struct BrokenOrderWithNonCpkBooks {
    pub shop_id: i32,
    pub status: i32,
}

#[model(table_name = "cpk_books")]
pub struct NonCpkBook {
    pub id: Id<NonCpkBook>,
    pub broken_order_with_non_cpk_books_id: Option<i64>,
}

fn main() {}
