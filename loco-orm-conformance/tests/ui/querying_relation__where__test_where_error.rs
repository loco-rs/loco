// relation/where_test.rb:373 `Post.where(id: { "posts.author_id" => 10 })`: a column with a column
// nested under it. A column constant has no columns inside it, so rustc rejects the nesting (D3506).

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<i64>,
    pub title: String,
}

async fn bad(db: &Db) -> Result<Option<Post>> {
    Post::filter(Post::id.author_id.eq(10)).first().on(db).await
}

fn main() {}
