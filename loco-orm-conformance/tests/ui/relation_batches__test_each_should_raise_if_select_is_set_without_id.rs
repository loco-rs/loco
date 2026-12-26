// batches_test.rb:57 `Post.select(:title).find_each(batch_size: 1)` raises `ArgumentError` (select without the primary key). A
// partial select is a `Select`, not a `Query`: batching is not defined on it, so the call does not compile.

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

async fn each(db: &Db) -> Result<()> {
    Post::query().select(Post::title).batch_size(1).find_each(db, |_| Ok(())).await
}

fn main() {}
// probe-expects: E0599
