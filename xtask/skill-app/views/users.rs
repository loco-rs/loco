use serde::Serialize;

use crate::models::user::User;

#[derive(Debug, Serialize)]
pub struct UserView {
    pub email: String,
}

impl From<&User> for UserView {
    fn from(user: &User) -> Self {
        Self {
            email: user.email.clone(),
        }
    }
}
