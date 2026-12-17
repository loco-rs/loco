use loco_rs::prelude::*;

use super::posts::Post;

#[model(crate = loco_rs::orm, timestamps)]
#[has_and_belongs_to_many(posts: Post, join_table = "posts_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    #[validate(length(minimum = 1, maximum = 30), uniqueness)]
    pub name: String,
}
