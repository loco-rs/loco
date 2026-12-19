// finder_test.rb:494 `Customer.where(name: "David").include?(topic)` answers false for a record of another class. Asking a `Topic`
// query about a record's key takes an `Id<Topic>`; the key of a post is an `Id<Post>`.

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

async fn include(post: Post, db: &Db) -> Result<bool> {
    Topic::filter(Topic::title.eq("David")).filter(Topic::id.eq(post.id)).exists().on(db).await
}

fn main() {}
