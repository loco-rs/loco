// join_model_test.rb:758 `Post.includes(:nonexistent_relation)` and `.eager_load(:nonexistent_relation)` raise `ConfigurationError` ("Can't join 'Post' to association named
// 'nonexistent_relation'"). A relation is an associated item of the model: one the model does not declare is not a name.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

async fn load(db: &Db) -> Result<()> {
    Post::query().includes(Post::nonexistent_relation).find(Id::new(1), db).await?;
    Post::query().eager_load(Post::nonexistent_relation).find(Id::new(1), db).await?;
    Post::query()
        .eager_load(Post::nonexistent_relation)
        .includes(Post::nonexistent_relation)
        .find(Id::new(1), db)
        .await?;
    Ok(())
}

fn main() {}
// probe-expects: E0599
