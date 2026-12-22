//! Resetting a forgotten password by mail: `resources!(passwords).param("token")`.
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{mailers::passwords_mailer::PasswordsMailer, models::user::User};

#[derive(Debug, Deserialize)]
pub struct EmailParams {
    pub email: String,
}

#[derive(Debug, Deserialize)]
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
        PasswordsMailer::reset(&ctx, &user)?
            .deliver_later(&ctx)
            .await?;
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
