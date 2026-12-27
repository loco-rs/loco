use loco_rs::prelude::*;

use super::{comment::Comment, post::Post};

#[model(crate = loco_rs::orm, timestamps)]
#[has_secure_password(algorithm = argon2id)]
#[has_many(posts: Post)]
#[has_many(comments: Comment)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
    #[validate(email, uniqueness)]
    pub email: String,
}

#[async_trait]
impl SessionUser for User {
    async fn find_by_session_id(_ctx: &AppContext, id: &str) -> Result<Option<Self>> {
        let Ok(id) = id.parse::<i64>() else {
            return Ok(None);
        };
        Ok(User::find_by(User::id.eq(Id::from(id))).await?)
    }
}
