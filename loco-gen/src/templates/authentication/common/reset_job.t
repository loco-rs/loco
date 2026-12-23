to: "src/jobs/password_reset_mail_job.rs"
skip_exists: true
message: "Job `PasswordResetMailJob` added in `src/jobs/password_reset_mail_job.rs`."
injections:
- into: "src/jobs/mod.rs"
  append: true
  skip_if: "pub mod password_reset_mail_job;"
  content: "pub mod password_reset_mail_job;"
---
use loco_rs::prelude::*;

use crate::{mailers::passwords_mailer::PasswordsMailer, models::user::User};

/// Mails the password reset link. The queue holds the user's id only: the
/// token is made here, when the mail is sent.
pub struct PasswordResetMailJob;

impl Job for PasswordResetMailJob {
    type Args = User;

    fn queue() -> Option<&'static str> {
        Some("mailer")
    }

    async fn perform(ctx: &AppContext, user: User) -> Result<()> {
        PasswordsMailer::reset(ctx, &user)?.deliver_now(ctx).await
    }
}
