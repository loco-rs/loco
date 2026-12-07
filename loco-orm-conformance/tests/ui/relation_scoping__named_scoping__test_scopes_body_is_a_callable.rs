// scoping/named_scoping_test.rb:178 `scope :containing_the_letter_z, where("body LIKE '%z%'")` raises `ArgumentError` ("The scope body needs to be callable"). A
// default scope is a function over the query: a value that is not callable does not compile.

use loco_orm::prelude::*;

#[model(table = "posts", default_scope = 5)]
pub struct Post {
    pub id: Id<Post>,
    pub body: Option<String>,
}

fn main() {}
