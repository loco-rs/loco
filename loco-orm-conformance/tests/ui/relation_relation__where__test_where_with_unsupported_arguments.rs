// relation/where_test.rb:518 `Author.where(42)` raises `ArgumentError`. A condition is a `Cond`, so an integer does not type-check.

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

fn by() -> Query<Post> {
    Post::filter(42)
}

fn main() {}
