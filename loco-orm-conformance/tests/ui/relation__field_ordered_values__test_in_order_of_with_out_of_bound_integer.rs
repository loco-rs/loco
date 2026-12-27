// relation/field_ordered_values_test.rb:121 `in_order_of(:id, [max_integer, 1])` with a value past the column type: a key is an `i64`, and a type that holds a value past it is not one.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

fn f() {
    let _ = Post::query().in_order_of(Post::id, [Id::new(9_223_372_036_854_775_808_u64), Id::new(1)]);
}

fn main() {}
