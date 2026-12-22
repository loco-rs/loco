use loco_rs::prelude::*;
use serde::Serialize;

use crate::{
    models::{post::Post, user::User},
    views::posts::PostView,
};

pub struct PostMailer;

impl Mailer for PostMailer {
    // new
    fn defaults() -> MailDefaults {
        // new
        MailDefaults::new()
            .from("Blog <notify@blog.example>")
            .reply_to("support@blog.example") // new
    }
}

/// What the `updated` templates see: Rails' instance variables, as a typed struct.
#[derive(Serialize)]
pub struct Updated {
    pub name: String,
    pub post: PostView,
}

impl PostMailer {
    pub fn updated(post: &Post, to: &User) -> Mail<Updated> {
        // new
        let locals = Updated {
            name: to.name.clone(),
            post: PostView::new(post),
        };
        Self::mail("updated", locals)
            .to(&to.email)
            .subject(format!("{} was updated", post.title)) // new
    }
}
