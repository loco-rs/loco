// relation/select_test.rb:206 `Post.select` raises `ArgumentError` ("Call `select' with at least one field"). `select` takes the projection,
// so a call without one is a missing argument.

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
    let _ = Post::query().select();
}

fn main() {}
