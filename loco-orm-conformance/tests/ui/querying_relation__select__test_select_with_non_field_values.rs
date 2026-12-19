// relation/select_test.rb:16 `Post.select("1", "foo()", :bar)`: `:bar` names no column of posts. A
// select names columns by their constants, and `Post::bar` does not exist: the Rails error moved to
// compile time (D3506). (`"1"` and `"foo()"` are `sql::raw_expr`.)

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

async fn bad(db: &Db) -> Result<Vec<String>> {
    Post::query().select(Post::bar).all(db).await
}

fn main() {}
// probe-expects: E0599
