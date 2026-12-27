//! Signing in and out: `resource!(session)`.
use axum::http::{header, HeaderMap};
use loco_rs::{
    auth::session::{safe_return_to, Session as Cookies},
    prelude::*,
};
use serde::Deserialize;

use crate::models::{session::Session, user::User};

#[derive(FilteredDebug, Deserialize)]
pub struct NewParams {
    /// Where a signed-out browser was going.
    pub return_to: Option<String>,
}

#[derive(FilteredDebug, Deserialize)]
pub struct SessionParams {
    pub email: String,
    pub password: String,
    pub return_to: Option<String>,
}

/// The sign-in form.
///
/// # Errors
///
/// When the view does not render.
pub async fn new(
    ViewEngine(v): ViewEngine<TeraView>,
    Query(params): Query<NewParams>,
) -> Result<Response> {
    let return_to = params.return_to.as_deref().and_then(safe_return_to);
    format::view(&v, "sessions/new.html", data!({ "return_to": return_to }))
}

/// Signs in.
///
/// # Errors
///
/// When the database cannot be reached.
pub async fn create(
    cookies: Cookies,
    ip: RemoteIP,
    headers: HeaderMap,
    Form(params): Form<SessionParams>,
) -> Result<Response> {
    let by_email = User::email.eq(params.email.as_str());
    let Some(user) = User::authenticate_by(by_email, &params.password).await? else {
        let cookies = cookies.flash("alert", "Try another email address or password.")?;
        return format::render().session(cookies)?.redirect(&path(new, ())?);
    };
    let agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok());
    let session = Session::start(&user, ip, agent).await?;
    let return_to = params.return_to.as_deref().and_then(safe_return_to);
    format::render()
        .session(cookies.renew().set_user_id(session.token))?
        .redirect(return_to.as_deref().unwrap_or("/"))
}

/// Signs out.
///
/// # Errors
///
/// When the database cannot be reached.
pub async fn destroy(cookies: Cookies) -> Result<Response> {
    if let Some(token) = cookies.user_id() {
        Session::end(&token).await?;
    }
    format::render()
        .session(cookies.clear())?
        .redirect(&path(new, ())?)
}
