// relation/where_chain_test.rb:212 `Post.where.not(nil)` raises `ArgumentError`. A condition is a `Cond`, so `None` does not type-check.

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

fn not() -> Query<Post> {
    Post::filter(None::<bool>)
}

fn main() {}
