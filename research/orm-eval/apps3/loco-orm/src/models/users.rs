use loco_rs::prelude::*;

use super::{comments::Comment, posts::Post};

#[model(crate = loco_rs::orm, timestamps)]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(comments: Comment, foreign_key = author_id)]
pub struct User {
    pub id: Id<User>,
    #[validate(presence)]
    pub name: String,
    #[validate(email, unique)]
    pub email: String,
}
