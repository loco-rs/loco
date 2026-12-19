// relations_test.rb:2119 `Post.all.find_by!` raises `ArgumentError`. `find_by` takes the condition, so a call without one is a missing argument.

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

async fn find_by(db: &Db) -> Result<Post> {
    Post::query().find_by().on(db).await.required()
}

fn main() {}
