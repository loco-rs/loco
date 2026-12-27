to: "src/controllers/sessions.rs"
skip_exists: true
message: "Controller `sessions` added: sign in at `/session/new`."
injections:
- into: "src/controllers/mod.rs"
  append: true
  skip_if: "pub mod sessions;"
  content: "pub mod sessions;"
- into: "src/routes.rs"
  at: routes
  skip_if: "resource!\\(controllers::sessions"
  content: |2-
        routes.layer(RequireAuthentication);
        routes.allow_unauthenticated(|routes| {
            let period = std::time::Duration::from_mins(3);
            routes
                .post("/session", controllers::sessions::create)
                .rate_limit(10, period);
            routes.resource(
                resource!(controllers::sessions, only: [new, destroy])
                    .name("session")
                    .path("session"),
            );
            routes
                .post("/passwords", controllers::passwords::create)
                .rate_limit(10, period);
            routes.resources(
                resources!(controllers::passwords, only: [new, edit, update]).param("token"),
            );
        });
---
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

#[derive(FilteredDebug, Deserialize, Validate)]
pub struct SessionParams {
    pub email: String,
    pub password: String,
    pub return_to: Option<String>,
}

/// The sign-in form.
///
/// # Errors
///
/// When the props do not serialize.
pub async fn new(
    inertia: Inertia,
    Query(params): Query<NewParams>,
) -> Result<Response> {
    let return_to = params.return_to.as_deref().and_then(safe_return_to);
    inertia.render("sessions/New", data!({ "return_to": return_to }))
}

/// Signs in.
///
/// # Errors
///
/// When the database cannot be reached.
pub async fn create(
    inertia: Inertia,
    cookies: Cookies,
    ip: RemoteIP,
    headers: HeaderMap,
    form: Result<Valid<Json<SessionParams>>, Invalid>,
) -> Result<Response> {
    let params = match form {
        Ok(Valid(Json(params))) => params,
        Err(invalid) => {
            let cookies = invalid.flash_errors(cookies)?;
            return inertia.session(cookies)?.redirect(&path(new, ())?);
        }
    };
    let by_email = User::email.eq(params.email.as_str());
    let Some(user) = User::authenticate_by(by_email, &params.password).await? else {
        let cookies = cookies.flash("alert", "Try another email address or password.")?;
        return inertia.session(cookies)?.redirect(&path(new, ())?);
    };
    let agent = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok());
    let session = Session::start(&user, ip, agent).await?;
    let return_to = params.return_to.as_deref().and_then(safe_return_to);
    inertia
        .session(cookies.renew().set_user_id(session.token))?
        .redirect(return_to.as_deref().unwrap_or("/"))
}

/// Signs out.
///
/// # Errors
///
/// When the database cannot be reached.
pub async fn destroy(inertia: Inertia, cookies: Cookies) -> Result<Response> {
    if let Some(token) = cookies.user_id() {
        Session::end(&token).await?;
    }
    inertia
        .session(cookies.clear())?
        .redirect(&path(new, ())?)
}
