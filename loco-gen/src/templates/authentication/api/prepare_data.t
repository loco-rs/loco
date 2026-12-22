to: "tests/requests/prepare_data.rs"
skip_exists: true
injections:
- into: "tests/requests/mod.rs"
  append: true
  skip_if: "mod prepare_data;"
  content: "#[allow(dead_code)]\nmod prepare_data;"
---
use loco_rs::{prelude::*, TestServer};
use {{ pkg_name }}::models::{session::Session, user::User};
use axum::http::{header, HeaderName, HeaderValue};
use loco_rs::auth::jwt::JWT;

/// A signed-in user, for request tests.
pub struct LoggedInUser {
    pub user: User,
    pub token: String,
}

/// Creates a user and signs them in.
pub async fn init_user_login(_request: &TestServer, ctx: &AppContext) -> LoggedInUser {
    let user = User::register("test@loco.com", "securepassword")
        .await
        .expect("a user");
    let session = Session::start(&user, RemoteIP::None, None)
        .await
        .expect("a session");
    let jwt = ctx.config.get_jwt_config().expect("auth.jwt");
    let token = JWT::new(&jwt.secret)
        .generate_token(jwt.expiration, session.token, serde_json::Map::new())
        .expect("a token");
    LoggedInUser { user, token }
}

/// The header that sends `token`.
#[must_use]
pub fn auth_header(token: &str) -> (HeaderName, HeaderValue) {
    let value = HeaderValue::from_str(&format!("Bearer {token}")).expect("a header value");
    (header::AUTHORIZATION, value)
}
