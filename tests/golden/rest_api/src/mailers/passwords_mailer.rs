use loco_rs::prelude::*;
use serde::Serialize;

use crate::models::user::User;

pub struct PasswordsMailer;

impl Mailer for PasswordsMailer {}

/// What the `reset` templates see (`assets/views/passwords_mailer/`). It has
/// no `Debug`, so the link is not printed by accident.
#[derive(Serialize)]
pub struct Reset {
    pub reset_url: String,
}

impl PasswordsMailer {
    /// The link to set a new password with. It works for 15 minutes, once.
    /// `PasswordResetJob` sends it, so the queue never holds the link.
    ///
    /// # Errors
    ///
    /// When the token cannot be signed (`auth.session.secret` is not set).
    pub fn reset(ctx: &AppContext, user: &User) -> Result<Mail<Reset>> {
        let token = user.password_reset_token()?;
        // A page of the client app, which sends the new password to
        // `PATCH /api/passwords/{token}`.
        let reset_url = format!("{}/passwords/{token}/edit", ctx.config.server.full_url());
        Ok(Self::mail("reset", Reset { reset_url })
            .to(&user.email)
            .subject("Reset your password"))
    }
}
