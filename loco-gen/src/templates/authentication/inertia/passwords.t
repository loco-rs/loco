to: "src/controllers/passwords.rs"
skip_exists: true
message: "Controller `passwords` added: a forgotten password is reset by mail from `/passwords/new`."
injections:
- into: "src/controllers/mod.rs"
  append: true
  skip_if: "pub mod passwords;"
  content: "pub mod passwords;"
---
//! Resetting a forgotten password by mail: `resources!(passwords).param("token")`.
use std::time::Duration;

use loco_rs::{auth::session::Session as Cookies, prelude::*};
use serde::Deserialize;

use super::sessions;
use crate::{
    jobs::password_reset_job::{PasswordResetArgs, PasswordResetJob},
    models::user::User,
};

/// How long the reset mail waits, so that writing it cannot slow down the
/// answer and tell a known address from an unknown one.
const RESET_MAIL_DELAY: Duration = Duration::from_secs(1);

#[derive(FilteredDebug, Deserialize, Validate)]
pub struct EmailParams {
    pub email: String,
}

#[derive(FilteredDebug, Deserialize, Validate)]
pub struct PasswordParams {
    pub password: String,
    pub password_confirmation: String,
}

/// The form that asks for the email address.
///
/// # Errors
///
/// When the props do not serialize.
pub async fn new(inertia: Inertia) -> Result<Response> {
    inertia.render("passwords/New", data!({}))
}

/// Mails the reset link. The answer does not tell whether the address is known.
///
/// # Errors
///
/// When the job cannot be queued.
pub async fn create(
    State(ctx): State<AppContext>,
    inertia: Inertia,
    cookies: Cookies,
    form: Result<Valid<Json<EmailParams>>, Invalid>,
) -> Result<Response> {
    let params = match form {
        Ok(Valid(Json(params))) => params,
        Err(invalid) => {
            let cookies = invalid.flash_errors(cookies)?;
            return inertia.session(cookies)?.redirect(&path(new, ())?);
        }
    };
    // Queued for every address: looking it up here would show in the time the
    // answer takes.
    let args = Json(PasswordResetArgs { email: params.email });
    PasswordResetJob::set()
        .wait(RESET_MAIL_DELAY)
        .perform_later(&ctx, &args)
        .await?;
    let cookies = cookies.flash(
        "notice",
        "Password reset instructions sent (if user with that email address exists).",
    )?;
    inertia.session(cookies)?.redirect(&path(sessions::new, ())?)
}

/// The form for the new password, from the link in the mail.
///
/// # Errors
///
/// When the props do not serialize.
pub async fn edit(
    inertia: Inertia,
    cookies: Cookies,
    Path(token): Path<String>,
) -> Result<Response> {
    if User::find_by_password_reset_token(&token).await?.is_none() {
        return invalid_link(inertia, cookies);
    }
    inertia.render("passwords/Edit", data!({ "token": token }))
}

/// Sets the new password.
///
/// # Errors
///
/// When the database cannot be reached.
pub async fn update(
    inertia: Inertia,
    cookies: Cookies,
    Path(token): Path<String>,
    form: Result<Valid<Json<PasswordParams>>, Invalid>,
) -> Result<Response> {
    let Some(user) = User::find_by_password_reset_token(&token).await? else {
        return invalid_link(inertia, cookies);
    };
    let params = match form {
        Ok(Valid(Json(params))) => params,
        Err(invalid) => {
            let cookies = invalid.flash_errors(cookies)?;
            return inertia.session(cookies)?.redirect(&path(edit, token)?);
        }
    };
    match user
        .reset_password(&params.password, &params.password_confirmation)
        .await
    {
        Ok(Some(_)) => {
            let cookies = cookies.flash("notice", "Password has been reset.")?;
            inertia.session(cookies)?.redirect(&path(sessions::new, ())?)
        }
        Ok(None) => invalid_link(inertia, cookies),
        Err(orm::Error::Validation(errors)) => {
            let cookies = cookies.flash_errors(&errors.into())?;
            inertia.session(cookies)?.redirect(&path(edit, token)?)
        }
        Err(err) => Err(err.into()),
    }
}

fn invalid_link(inertia: Inertia, cookies: Cookies) -> Result<Response> {
    let cookies = cookies.flash("alert", "Password reset link is invalid or has expired.")?;
    inertia.session(cookies)?.redirect(&path(new, ())?)
}
