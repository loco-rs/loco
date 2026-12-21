to: "src/controllers/sessions.rs"
skip_exists: true
message: "Controller `sessions` added: `POST /api/session` signs in and answers a token."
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
            routes.scope("/api", |routes| {
                let limit = RateLimit::new(10, std::time::Duration::from_secs(180));
                routes.resource(
                    resource!(crate::controllers::sessions, only: [create])
                        .name("session")
                        .path("session")
                        .layer(limit.clone()),
                );
                routes.resource(
                    resource!(crate::controllers::sessions, only: [show, destroy])
                        .name("session")
                        .path("session"),
                );
                routes.resources(resources!(crate::controllers::passwords, only: [create]).layer(limit));
                routes.resources(
                    resources!(crate::controllers::passwords, only: [update]).param("token"),
                );
            });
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
//!
//! The token is a JWT that names a row in `sessions`, so ending the session
//! ends the token too. Send it as `Authorization: Bearer <token>`.
use axum::http::{header, HeaderMap};
use loco_rs::{auth::jwt::JWT, prelude::*};
use serde::{Deserialize, Serialize};
use serde_json::Map;

use crate::models::{session::Session, user::User};

#[derive(Debug, Deserialize)]
pub struct SessionParams {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize)]
pub struct SessionView {
    pub token: String,
    pub user: UserView,
}

#[derive(Debug, Serialize)]
pub struct UserView {
    pub id: i64,
    pub email: String,
}

impl UserView {
    #[must_use]
    pub fn new(user: &User) -> Self {
        Self {
            id: *user.id.get(),
            email: user.email.clone(),
        }
    }
}

/// Who is signed in.
///
/// # Errors
///
/// When the response cannot be built.
pub async fn show(CurrentUser(user): CurrentUser<User>) -> Result<Response> {
    format::json(UserView::new(&user))
}

/// Signs in.
///
/// # Errors
///
/// `401` when the email or the password is wrong.
pub async fn create(
    State(ctx): State<AppContext>,
    ip: RemoteIP,
    headers: HeaderMap,
    Json(params): Json<SessionParams>,
) -> Result<Response> {
    let by_email = User::email.eq(params.email.as_str());
    let Some(user) = User::authenticate_by(by_email, &params.password).await? else {
        return unauthorized("Try another email address or password.");
    };
    let agent = headers.get(header::USER_AGENT).and_then(|v| v.to_str().ok());
    let session = Session::start(&user, ip, agent).await?;
    let jwt = ctx.config.get_jwt_config()?;
    let token = JWT::new(&jwt.secret).generate_token(jwt.expiration, session.token, Map::new())
        .map_err(Error::msg)?;
    format::json(SessionView {
        token,
        user: UserView::new(&user),
    })
}

/// Signs out: the token stops working.
///
/// # Errors
///
/// When the database cannot be reached.
pub async fn destroy(auth: auth::JWT) -> Result<Response> {
    Session::end(&auth.claims.pid).await?;
    format::empty_json()
}
{%- if not routes_file %}

/// Rails' `resource :session`, with its sign-in limited to 10 tries in 3
/// minutes from one address.
pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api")
        .get("/session", show)
        .post("/session", create)
        .rate_limit(10, std::time::Duration::from_secs(180))
        .delete("/session", destroy)
}
{%- endif %}
