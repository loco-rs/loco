// relation/or_test.rb:136 `Post.where(id: [1, 2, 3]).or(title: "Rails")` raises `ArgumentError` ("Pass an ActiveRecord::Relation object
// instead"). `or` takes a `Query`, so a bare condition does not type-check.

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

fn or() -> Query<Post> {
    Post::filter(Post::id.in_list([Id::new(1), Id::new(2)])).or(Post::title.eq("Rails"))
}

fn main() {}
