// relation/select_test.rb:95 `Post.select(posts: { "UPPER(title)" => :post_title }).take` raises `StatementInvalid`. A selected item is a
// typed column or expression, never a SQL string.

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

async fn select(db: &Db) -> Result<Option<String>> {
    Post::query().select("UPPER(title)").first().on(db).await
}

fn main() {}
