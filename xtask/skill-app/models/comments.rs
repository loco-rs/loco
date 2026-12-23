use loco_rs::prelude::*;

use super::posts::Post;

#[model(crate = loco_rs::orm, timestamps)]
#[derive(serde::Deserialize)]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub body: String,
}
