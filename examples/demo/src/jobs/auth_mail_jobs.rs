//! The mails that carry a token. Each job is queued with the user's id only;
//! the token is read when the mail is built.
use loco_rs::prelude::*;

use crate::{mailers::auth::AuthMailer, models::users::User};

/// Mails the link that verifies an email address.
pub struct WelcomeMailJob;

impl Job for WelcomeMailJob {
    type Args = User;

    fn queue() -> Option<&'static str> {
        Some("mailer")
    }

    async fn perform(ctx: &AppContext, user: User) -> Result<()> {
        AuthMailer::deliver_welcome(ctx, &user).await
    }
}

/// Mails the token that resets a password.
pub struct ResetMailJob;

impl Job for ResetMailJob {
    type Args = User;

    fn queue() -> Option<&'static str> {
        Some("mailer")
    }

    async fn perform(ctx: &AppContext, user: User) -> Result<()> {
        AuthMailer::deliver_forgot_password(ctx, &user).await
    }
}

/// Mails the link that signs in without a password.
pub struct MagicLinkMailJob;

impl Job for MagicLinkMailJob {
    type Args = User;

    fn queue() -> Option<&'static str> {
        Some("mailer")
    }

    async fn perform(ctx: &AppContext, user: User) -> Result<()> {
        AuthMailer::deliver_magic_link(ctx, &user).await
    }
}
