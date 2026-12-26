// statement_cache_test.rb:125 `Book.where(id: params.bind)` with a value past the column type: a bind is typed, a number past an `i64` cannot be written.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

async fn f(db: &Db) {
    let _ = Post::find(Id::new(18446744073709551616)).on(db).await;
}

fn main() {}
