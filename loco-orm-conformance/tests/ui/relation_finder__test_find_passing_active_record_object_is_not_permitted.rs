// finder_test.rb:166 `Topic.find(Topic.last)` raises `ArgumentError` ("You are passing an instance of ActiveRecord::Base to
// `find`"). `find` takes an `Id<Topic>`, not a record.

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

async fn find(last: Topic, db: &Db) -> Result<Topic> {
    Topic::find(last).on(db).await
}

fn main() {}
