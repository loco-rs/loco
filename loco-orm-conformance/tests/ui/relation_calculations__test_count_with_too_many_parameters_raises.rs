// calculations_test.rb:766 `Account.count(1, 2, 3)` raises `ArgumentError`. `count` takes the executor and nothing else.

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

async fn count(db: &Db) -> Result<i64> {
    Post::query().count(1, 2, 3, db).await
}

fn main() {}
