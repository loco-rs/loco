to: "src/controllers/passwords.rs"
skip_exists: true
message: "Controller `passwords` added: a forgotten password is reset by mail from `/passwords/new`."
injections:
- into: "src/controllers/mod.rs"
  append: true
  skip_if: "pub mod passwords;"
  content: "pub mod passwords;"
---
//! Resetting a forgotten password by mail: `resources!(passwords, param: "token")`.
use loco_rs::{auth::session::Session as Cookies, prelude::*};
use serde::Deserialize;

use super::sessions;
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

/// The form that asks for the email address.
///
/// # Errors
///
/// When the view does not render.
pub async fn new(ViewEngine(v): ViewEngine<TeraView>) -> Result<Response> {
    format::view(&v, "passwords/new.html", data!({}))
}

/// Mails the reset link. The answer does not tell whether the address is known.
///
/// # Errors
///
/// When the mail cannot be queued.
pub async fn create(
    State(ctx): State<AppContext>,
    cookies: Cookies,
    Form(params): Form<EmailParams>,
) -> Result<Response> {
    if let Some(user) = User::find_by_email(&params.email).await? {
        PasswordsMailer::reset(&ctx, &user)?.deliver_later(&ctx).await?;
    }
    let cookies = cookies.flash(
        "notice",
        "Password reset instructions sent (if user with that email address exists).",
    )?;
    Ok((cookies, format::redirect(&path(sessions::new, ())?)?).into_response())
}

/// The form for the new password, from the link in the mail.
///
/// # Errors
///
/// When the view does not render.
pub async fn edit(
    ViewEngine(v): ViewEngine<TeraView>,
    cookies: Cookies,
    Path(token): Path<String>,
) -> Result<Response> {
    if User::find_by_password_reset_token(&token).await?.is_none() {
        return invalid_link(cookies);
    }
    format::view(&v, "passwords/edit.html", data!({ "token": token }))
}

/// Sets the new password.
///
/// # Errors
///
/// When the database cannot be reached.
pub async fn update(
    cookies: Cookies,
    Path(token): Path<String>,
    Form(params): Form<PasswordParams>,
) -> Result<Response> {
    let Some(user) = User::find_by_password_reset_token(&token).await? else {
        return invalid_link(cookies);
    };
    match user
        .reset_password(&params.password, &params.password_confirmation)
        .await
    {
        Ok(_) => {
            let cookies = cookies.flash("notice", "Password has been reset.")?;
            Ok((cookies, format::redirect(&path(sessions::new, ())?)?).into_response())
        }
        Err(orm::Error::Validation(errors)) => {
            let cookies = cookies.flash("alert", errors.full_messages().join(". "))?;
            Ok((cookies, format::redirect(&path(edit, token)?)?).into_response())
        }
        Err(err) => Err(err.into()),
    }
}

fn invalid_link(cookies: Cookies) -> Result<Response> {
    let cookies = cookies.flash("alert", "Password reset link is invalid or has expired.")?;
    Ok((cookies, format::redirect(&path(new, ())?)?).into_response())
}
{%- if not routes_file %}

/// Rails' `resources :passwords, param: :token`, with its mails limited to 10
/// in 3 minutes to one address.
pub fn routes() -> Routes {
    Routes::new()
        .get("/passwords/new", new)
        .post("/passwords", create)
        .rate_limit(10, std::time::Duration::from_secs(180))
        .get("/passwords/{token}/edit", edit)
        .patch("/passwords/{token}", update)
        .put("/passwords/{token}", update)
}
{%- endif %}
