// relations_test.rb:582 `Topic.where()` (and `.having()`, `.group()`, ...) raises `ArgumentError` ("The method .where() must contain arguments"). `filter`
// takes the condition, so a call without one is a missing argument.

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

fn none() -> Query<Topic> {
    Topic::filter()
}

fn main() {}
