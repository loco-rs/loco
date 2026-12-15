use loco_rs::prelude::*;

use super::{posts::Post, users::User};

#[model(crate = loco_rs::orm, timestamps)]
#[belongs_to(post: Post, counter_cache = comments_count)]
#[belongs_to(author: User, foreign_key = author_id)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub author_id: Id<User>,
    #[validate(presence)]
    pub body: String,
}
