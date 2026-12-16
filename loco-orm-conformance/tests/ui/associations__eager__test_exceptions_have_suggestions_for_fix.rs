// eager_test.rb:887 `Post.includes(:taggingz)` raises `AssociationNotFoundError` with "Did you mean? tagging". The relation is an associated item, so rustc itself
// names the misspelled relation and suggests the declared one.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
#[has_many(taggings: Tagging)]
pub struct Post {
    pub id: Id<Post>,
}

#[model(table_name = "taggings")]
#[belongs_to(post: Post)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
}

async fn load(db: &Db) -> Result<Post> {
    Post::query().includes(Post::taggingz).find(Id::new(6), db).await
}

fn main() {}
// probe-expects: E0599
