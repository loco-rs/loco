use loco_rs::prelude::*;

use super::{post::Post, user::User};

#[model(crate = loco_rs::orm, timestamps)]
#[belongs_to(post: Post)] // new: adds `pub post_id: Id<Post>`
#[belongs_to(user: User)] // new: adds `pub user_id: Id<User>`
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
}
