use loco_rs::prelude::*;

use crate::models::user::User;

pub struct UserMailer;

impl Mailer for UserMailer {}

impl UserMailer {
    pub fn welcome(user: &User) -> Mail<serde_json::Value> {
        Self::mail("welcome", data!({})).to(&user.email)
    }
}
