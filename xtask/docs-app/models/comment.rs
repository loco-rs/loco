use loco_rs::prelude::*;

use super::{post::Post, user::User};

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[belongs_to(post: Post, counter_cache = comments_count)]
#[belongs_to(user: User)]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
    pub content: Option<String>,
}
