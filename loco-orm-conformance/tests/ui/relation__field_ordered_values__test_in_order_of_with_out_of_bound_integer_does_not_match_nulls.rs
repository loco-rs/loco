// relation/field_ordered_values_test.rb:129 `in_order_of(:format_record_id, [max_integer + 1, 5])`: an `i32` column takes `i32` values; a value past it cannot be written.

use loco_orm::prelude::*;

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub format_record_id: Option<i32>,
}

fn f() {
    let _ = Book::query().in_order_of(Book::format_record_id, [i64::from(i32::MAX) + 1, 5]);
}

fn main() {}
