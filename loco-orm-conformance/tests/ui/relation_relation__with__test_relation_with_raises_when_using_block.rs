// relation/with_test.rb:140 `Post.all.with(attributes_for_inspect: :id) { }` raises `ArgumentError` ("does not accept a block"). `with_cte` takes the
// query only; a block is an extra argument.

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
    Post::query().with_cte(&Post::query(), || ())
}

fn main() {}
