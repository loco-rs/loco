// finder_test.rb:56 `Post.find(foo: "bar")` raises `RecordNotFound`. `find` takes an `Id<Post>`, never a hash of attributes.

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

async fn find(db: &Db) -> Result<Post> {
    Post::find(("foo", "bar")).on(db).await
}

fn main() {}
