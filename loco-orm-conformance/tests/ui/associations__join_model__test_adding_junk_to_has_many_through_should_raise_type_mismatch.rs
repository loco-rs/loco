// join_model_test.rb:549 `posts(:thinking).tags << "Uhh what now?"` raises `AssociationTypeMismatch`. `push` takes a `&Tag`, so a string does not type-check.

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

async fn add(post: Post, db: &Db) -> Result<Tagging> {
    post.assoc(Post::tags).push(&"Uhh what now?").on(db).await
}

fn main() {}
