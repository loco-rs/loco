// finder_test.rb:269 `Topic.exists?(Topic.new)` raises `ArgumentError` ("You are passing an instance of ActiveRecord::Base to
// `exists?`"). The key of a row is an `Id<Topic>`: comparing it to a record does not type-check.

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

async fn exists(topic: Topic, db: &Db) -> Result<bool> {
    Topic::filter(Topic::id.eq(topic)).exists().on(db).await
}

fn main() {}
