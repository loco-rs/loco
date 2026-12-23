use serde::Serialize;

use crate::models::user::User;

#[derive(Debug, Serialize)]
pub struct UserResponse {
    pub email: String,
}

impl From<&User> for UserResponse {
    fn from(user: &User) -> Self {
        Self {
            email: user.email.clone(),
        }
    }
}
