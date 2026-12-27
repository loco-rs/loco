// join_model_test.rb:619 `post.tags.delete("1")` removes the record whose id is that string. `delete_ids` takes keys of the
// target, so the string has to be parsed into one first.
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

// The same call with a key compiles.
fn delete_key(post: &Post) {
    let _ = post.assoc(Post::tags).delete_ids([Id::<Tag>::new(1)]);
}

fn delete(post: &Post) {
    let _ = post.assoc(Post::tags).delete_ids(["1"]);
}

fn main() {}
