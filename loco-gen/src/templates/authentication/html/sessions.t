to: "src/controllers/sessions.rs"
skip_exists: true
message: "Controller `sessions` added: sign in at `/session/new`."
injections:
- into: "src/controllers/mod.rs"
  append: true
  skip_if: "pub mod sessions;"
  content: "pub mod sessions;"
{%- if routes_file %}
- into: "src/routes.rs"
  after: "fn draw\\("
  skip_if: "resource!\\(crate::controllers::sessions"
  content: |2-
        routes.layer(RequireAuthentication);
        routes.allow_unauthenticated(|routes| {
            let limit = RateLimit::new(10, std::time::Duration::from_secs(180));
            routes.resource(
                resource!(crate::controllers::sessions, only: [create])
                    .name("session")
                    .path("session")
                    .layer(limit.clone()),
            );
            routes.resource(
                resource!(crate::controllers::sessions, only: [new, destroy])
                    .name("session")
                    .path("session"),
            );
            routes.resources(resources!(crate::controllers::passwords, only: [create]).layer(limit));
            routes.resources(
                resources!(crate::controllers::passwords, only: [new, edit, update]).param("token"),
            );
        });
{%- else %}
- into: "src/app.rs"
  after: "AppRoutes::"
  skip_if: "controllers::sessions::routes"
  content: |2-
                .require_authentication()
                .allow_unauthenticated(|routes| {
                    routes
                        .add_route(controllers::sessions::routes())
                        .add_route(controllers::passwords::routes())
                })
{%- endif %}
---
//! Signing in and out: `resource!(session)`.
use axum::http::{header, HeaderMap};
use loco_rs::{
    auth::session::{safe_return_to, Session as Cookies},
    prelude::*,
};
use serde::Deserialize;

use crate::models::{session::Session, user::User};

#[derive(Debug, Deserialize)]
pub struct NewParams {
    /// Where a signed-out browser was going.
    pub return_to: Option<String>,
}

#[derive(Debug, Deserialize)]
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
        return Ok((cookies, format::redirect(&path(new, ())?)?).into_response());
    };
    let agent = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok());
    let session = Session::start(&user, ip, agent).await?;
    let return_to = params.return_to.as_deref().and_then(safe_return_to);
    Ok((
        cookies.renew().set_user_id(session.token),
        format::redirect(return_to.as_deref().unwrap_or("/"))?,
    )
        .into_response())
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
    Ok((cookies.clear(), format::redirect(&path(new, ())?)?).into_response())
}
{%- if not routes_file %}

/// Rails' `resource :session`, with its sign-in limited to 10 tries in 3
/// minutes from one address.
pub fn routes() -> Routes {
    Routes::new()
        .get("/session/new", new)
        .post("/session", create)
        .rate_limit(10, std::time::Duration::from_secs(180))
        .delete("/session", destroy)
}
{%- endif %}
