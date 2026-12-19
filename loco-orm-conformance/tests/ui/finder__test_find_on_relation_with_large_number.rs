// finder_test.rb:712 `Topic.where("1=1").find(9999999999999999999999999999999)`: a key is an `i64`, a number that does not fit one cannot be written.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

async fn f(db: &Db) {
    let _ = Post::query().find(9999999999999999999999999999999_i64).on(db).await;
}

fn main() {}
