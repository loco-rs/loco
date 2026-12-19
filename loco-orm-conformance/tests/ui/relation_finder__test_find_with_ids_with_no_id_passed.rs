// finder_test.rb:151 `Topic.find` with no id raises `RecordNotFound`. `find` takes the id, so a call without one is a missing argument.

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

async fn find(db: &Db) -> Result<Topic> {
    Topic::find().on(db).await
}

fn main() {}
