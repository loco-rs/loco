// relation/field_ordered_values_test.rb:121 `in_order_of(:id, [max_integer, 1])` with a value past the column type: a key is an `i64`; a value past it cannot be written.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

fn f() {
    let _ = Post::query().in_order_of(Post::id, [Id::new(9223372036854775808), Id::new(1)]);
}

fn main() {}
