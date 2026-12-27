use loco_rs::prelude::*;

use super::{post::Post, user::User};

#[model(crate = loco_rs::orm, timestamps)]
#[belongs_to(post: Post)]
#[belongs_to(user: User)]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
}
