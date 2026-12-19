// excluding_test.rb:104 `Post.excluding(post, comment)` raises `ArgumentError` ("You must only pass a single or collection of
// Post objects"). `excluding` takes `&Post`s, so a comment in the list does not type-check.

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

#[model(table_name = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
}

fn excluding(post: Post, comment: Comment) -> Query<Post> {
    Post::query().excluding([&post, &comment])
}

fn main() {}
