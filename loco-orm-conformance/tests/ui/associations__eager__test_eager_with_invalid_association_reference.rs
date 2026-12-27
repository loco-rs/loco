// eager_test.rb:865 `Post.includes(:monkeys).find(6)` raises `AssociationNotFoundError` ("Association named 'monkeys' was not found on Post"). A relation is an associated
// item of the model: one the model does not declare is not a name.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

async fn load(db: &Db) -> Result<Post> {
    Post::query().includes(Post::monkeys).find(Id::new(6), db).await
}

fn main() {}
// probe-expects: E0599
