// relation/select_test.rb:211 `Post.select("invalid_argument") { }` raises `ArgumentError` ("`select' with block doesn't take arguments"). `select`
// takes the projection only; a block is an extra argument.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn select() {
    let _ = Post::query().select(Post::title, || ());
}

fn main() {}
