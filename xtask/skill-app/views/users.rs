use serde::Serialize;

use crate::models::user::User;

#[derive(Debug, Serialize)]
pub struct UserView {
    pub email: String,
}

impl UserView {
    #[must_use]
    pub fn new(user: &User) -> Self {
        Self {
            email: user.email.clone(),
        }
    }
}
