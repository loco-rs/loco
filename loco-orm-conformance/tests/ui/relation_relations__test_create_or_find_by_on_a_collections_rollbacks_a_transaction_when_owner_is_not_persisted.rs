// relations_test.rb:1633 `car.wheels.create_or_find_by!(size: 1500)` on an owner that was not saved raises `RecordNotSaved`. A collection writer is
// reached from a stored record: a `NewPost` builder has no `assoc`.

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

async fn wheels(db: &Db) -> Result<Post> {
    Post::new().assoc(Post::posts).create_or_find_by(Post::new(), db).await
}

fn main() {}
// probe-expects: E0599
