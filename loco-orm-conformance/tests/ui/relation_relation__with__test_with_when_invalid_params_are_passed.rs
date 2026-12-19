// relation/with_test.rb:78 `Post.with(posts_with_tags: nil)` and `Post.with(posts_with_tags: [relation, 5])` raise `ArgumentError`. A common table is a
// `&Query`: `None` and an integer do not type-check.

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

fn with() -> Query<Post> {
    Post::query().with_cte(None).with_cte(&5)
}

fn main() {}
