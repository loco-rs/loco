// has_one_associations_test.rb:994 `Cpk::BrokenOrder` has_one :book with a composite primary key [shop_id, status] and one foreign key
// (`broken_order_id`): Rails raises CompositePrimaryKeyMismatchError when it is saved. A has_one over a composite key names one
// foreign key column per key column, so a single `foreign_key` does not fit and the macro rejects the declaration.

use loco_orm::prelude::*;

#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i32,
    pub id: i64,
    pub broken_order_id: Option<i64>,
}

#[model(table_name = "cpk_orders", primary_key = (shop_id, status))]
#[has_one(book: Book, foreign_key = broken_order_id)]
pub struct BrokenOrder {
    pub shop_id: i32,
    pub status: String,
}

fn main() {}
