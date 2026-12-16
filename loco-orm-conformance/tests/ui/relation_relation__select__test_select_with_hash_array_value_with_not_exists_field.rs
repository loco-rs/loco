// relation/select_test.rb:70 `Post.select(posts: [:bar, :id]).take` raises `StatementInvalid` (no column `bar`). A selected column is a
// field of the model, so a column the model does not have is not a name.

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

async fn select(db: &Db) -> Result<Option<(Option<String>, Id<Post>)>> {
    Post::query().select((Post::bar, Post::id)).first(db).await
}

fn main() {}
// probe-expects: E0599
