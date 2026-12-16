// relation/field_ordered_values_test.rb:129 `in_order_of(:format_record_id, [max_integer + 1, 5])`: an `i32` column takes `i32` values; a value past it cannot be written.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

fn f() {
    let _ = Post::query().in_order_of(Post::id, [Id::new(9223372036854775808_i64)]);
}

fn main() {}
