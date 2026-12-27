use loco_rs::prelude::*;

use crate::models::{post::Post, user::User};

pub struct PostMailer;

impl Mailer for PostMailer {}

impl PostMailer {
    pub fn updated(post: &Post, user: &User) -> Mail<serde_json::Value> {
        Self::mail("updated", serde_json::json!({ "title": post.title })).to(&user.email)
    }
}
