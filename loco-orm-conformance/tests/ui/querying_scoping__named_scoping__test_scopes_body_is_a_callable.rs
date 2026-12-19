// named_scoping_test.rb:178 `scope :containing_the_letter_z, where("body LIKE '%z%'")` raises `ArgumentError` ("The scope body needs to
// be callable."). A loco-orm default scope is a function the model names; a `Query` value in its place is a type error (D3116).
use loco_orm::prelude::*;

#[model(table_name = "posts", default_scope = Post::filter(Post::id.eq(Id::new(1))))]
pub struct Post {
    pub id: Id<Post>,
}

fn main() {}
