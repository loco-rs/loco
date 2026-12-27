to: "src/jobs/password_reset_job.rs"
skip_exists: true
message: "Job `PasswordResetJob` added in `src/jobs/password_reset_job.rs`."
injections:
- into: "src/jobs/mod.rs"
  append: true
  skip_if: "pub mod password_reset_job;"
  content: "pub mod password_reset_job;"
- into: "src/app.rs"
  at: jobs
  skip_if: "register::<([a-z_:]*::)?PasswordResetJob>"
  content: "jobs.register::<crate::jobs::password_reset_job::PasswordResetJob>();"
---
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{mailers::passwords_mailer::PasswordsMailer, models::user::User};

/// Mails a reset link to the address someone asked for one with, if a user
/// has it. The queue holds the address only: the token is made here, when the
/// mail is sent.
pub struct PasswordResetJob;

#[derive(FilteredDebug, Deserialize, Serialize)]
pub struct PasswordResetArgs {
    pub email: String,
}

impl Job for PasswordResetJob {
    type Args = Json<PasswordResetArgs>;

    fn queue() -> Option<&'static str> {
        Some("mailer")
    }

    async fn perform(ctx: &AppContext, Json(args): Json<PasswordResetArgs>) -> Result<()> {
        if let Some(user) = User::find_by_email(&args.email).await? {
            PasswordsMailer::reset(ctx, &user)?.deliver_now(ctx).await?;
        }
        Ok(())
    }
}
