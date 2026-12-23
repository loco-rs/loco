to: "src/controllers/passwords.rs"
skip_exists: true
message: "Controller `passwords` added: `POST /api/passwords` mails a reset link."
injections:
- into: "src/controllers/mod.rs"
  append: true
  skip_if: "pub mod passwords;"
  content: "pub mod passwords;"
---
//! Resetting a forgotten password by mail: `resources!(passwords).param("token")`.
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{jobs::password_reset_mail_job::PasswordResetMailJob, models::user::User};

#[derive(FilteredDebug, Deserialize)]
pub struct EmailParams {
    pub email: String,
}

#[derive(FilteredDebug, Deserialize)]
pub struct PasswordParams {
    pub password: String,
    pub password_confirmation: String,
}

/// Mails the reset link. The answer does not tell whether the address is known.
///
/// # Errors
///
/// When the mail cannot be queued.
pub async fn create(
    State(ctx): State<AppContext>,
    Json(params): Json<EmailParams>,
) -> Result<Response> {
    if let Some(user) = User::find_by_email(&params.email).await? {
        PasswordResetMailJob::perform_later(&ctx, &user).await?;
    }
    format::empty_json()
}

/// Sets the new password.
///
/// # Errors
///
/// `404` when the link is invalid or expired, `422` when the password is not
/// valid or the confirmation differs from it.
pub async fn update(
    Path(token): Path<String>,
    Json(params): Json<PasswordParams>,
) -> Result<Response> {
    let Some(user) = User::find_by_password_reset_token(&token).await? else {
        return not_found();
    };
    user.reset_password(&params.password, &params.password_confirmation)
        .await?;
    format::empty_json()
}
