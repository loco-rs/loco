// has_one_associations_test.rb:1006 `Cpk::BrokenOrderWithNonCpkBooks` has a composite key [shop_id, status] and a has_one :book whose
// foreign key is one column of a table with a single key: Rails raises CompositePrimaryKeyMismatchError on save. The same
// declaration does not compile here: the owner's key has two columns and the relation names one.

use loco_orm::prelude::*;

#[model(table_name = "books")]
pub struct NonCpkBook {
    pub id: Id<NonCpkBook>,
    pub broken_order_with_non_cpk_books_id: Option<i64>,
}

#[model(table_name = "cpk_orders", primary_key = (shop_id, status))]
#[has_one(book: NonCpkBook, foreign_key = broken_order_with_non_cpk_books_id)]
pub struct BrokenOrderWithNonCpkBooks {
    pub shop_id: i32,
    pub status: String,
}

fn main() {}
