// relation/where_chain_test.rb:40 `Post.where.associated(:cars)` raises `ArgumentError` ("An association named `:cars` does not exist on the
// model `Post`"). The relation is a field of the model: one it does not declare is not a name.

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

async fn associated(db: &Db) -> Result<Vec<Post>> {
    Post::query().joins(Post::cars).all(db).await
}

fn main() {}
// probe-expects: E0599
