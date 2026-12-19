// relation/select_test.rb:21 `Post.select("1" => :a, "foo()" => :b, :bar => :c)`: `:bar` names no
// column of posts, aliased or not; `Post::bar` does not exist (D3506).

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

async fn bad(db: &Db) -> Result<Vec<String>> {
    Post::query().select(Post::bar.as_("c")).all(db).await
}

fn main() {}
// probe-expects: E0599
