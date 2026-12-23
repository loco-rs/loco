to: "src/mailers/passwords_mailer.rs"
skip_exists: true
message: "Mailer `PasswordsMailer` added in `src/mailers/passwords_mailer.rs`."
injections:
- into: "src/mailers/mod.rs"
  append: true
  skip_if: "pub mod passwords_mailer;"
  content: "pub mod passwords_mailer;"
---
use loco_rs::prelude::*;
use serde::Serialize;

use crate::models::user::User;
{%- if html %}
use crate::controllers::passwords;
{%- endif %}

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
    /// Send it with `PasswordResetMailJob::perform_later(&ctx, &user)`, which
    /// queues the user and not the link.
    ///
    /// # Errors
    ///
    /// When the token cannot be signed (`auth.session.secret` is not set).
    pub fn reset(ctx: &AppContext, user: &User) -> Result<Mail<Reset>> {
        let token = user.password_reset_token()?;
{%- if html %}
        let reset_url = ctx.url_for(passwords::edit, token)?;
{%- else %}
        // A page of the client app, which sends the new password to
        // `PATCH /api/passwords/{token}`.
        let reset_url = format!("{}/passwords/{token}/edit", ctx.config.server.full_url());
{%- endif %}
        Ok(Self::mail("reset", Reset { reset_url })
            .to(&user.email)
            .subject("Reset your password"))
    }
}
