use loco_rs::prelude::*;

use super::{comment::Comment, post::Post};

// Sign-in (`SessionUser`, behind `CurrentUser<User>`) is the starter's auth, unchanged.
#[model(crate = loco_rs::orm, timestamps)]
#[has_many(posts: Post)]
#[has_many(comments: Comment)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
    #[validate(email, uniqueness)]
    pub email: String,
}
