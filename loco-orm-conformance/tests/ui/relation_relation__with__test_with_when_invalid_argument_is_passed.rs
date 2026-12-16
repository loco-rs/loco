// relation/with_test.rb:41 `Post.with(Post.where(type: "Post"))` raises `ArgumentError` ("Unsupported argument type"). A common table is a `&Query`: a
// value of another type does not type-check.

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

fn with(post: Post) -> Query<Post> {
    Post::query().with_cte(&post)
}

fn main() {}
