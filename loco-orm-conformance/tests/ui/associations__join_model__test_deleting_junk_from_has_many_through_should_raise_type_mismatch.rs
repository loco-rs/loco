// join_model_test.rb:605 `posts(:thinking).tags.delete(Object.new)` raises `AssociationTypeMismatch`. `delete` takes a `&Tag`, so an arbitrary object does not type-check.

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
    post.assoc(Post::tags).delete(&Object).on(db).await
}

struct Object;

fn main() {}
