// join_model_test.rb:619 `.delete("1")` removes the record whose id is that string. `delete` takes a `&` of the target model, so a string id does not type-check.

use loco_orm::prelude::*;

#[model(table_name = "tags")]
pub struct Tag {
    pub id: Id<Tag>,
}

#[model(table_name = "taggings")]
#[belongs_to(post: Post)]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub post_id: Id<Post>,
    pub tag_id: Id<Tag>,
}

#[model(table_name = "posts")]
#[has_many(taggings: Tagging)]
#[has_many(tags: Tag, through = taggings, source = tag)]
pub struct Post {
    pub id: Id<Post>,
}

async fn delete(post: Post, db: &Db) -> Result<u64> {
    post.assoc(Post::tags).delete(&"1").on(db).await
}

fn main() {}
