// relation/and_test.rb:19 `Author.and({ "id" => 123 })` raises `ArgumentError` ("Pass an ActiveRecord::Relation object instead"). `and`
// takes a `Query`, so a hash does not type-check.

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

fn and() -> Query<Post> {
    Post::query().and(("id", 123))
}

fn main() {}
