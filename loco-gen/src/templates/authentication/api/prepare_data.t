to: "tests/requests/prepare_data.rs"
skip_exists: true
injections:
- into: "tests/requests/mod.rs"
  append: true
  skip_if: "mod prepare_data;"
  content: "#[allow(dead_code)]\nmod prepare_data;"
---
use {{ pkg_name }}::models::{session::Session, user::User};

use axum::http::header;
use loco_rs::auth::jwt::JWT;
use loco_rs::testing::prelude::*;

/// Signs the `ann` fixture in: every later request of `app` carries a token.
pub async fn sign_in_ann(app: &mut TestApp) -> Result<User> {
    let user = app.fixture::<User>("ann").await?;
    let session = app.scope(Session::start(&user, RemoteIP::None, None)).await?;
    let jwt = app.ctx.config.get_jwt_config()?;
    let token = JWT::new(&jwt.secret)
        .generate_token(jwt.expiration, session.token, serde_json::Map::new())
        .map_err(loco_rs::Error::msg)?;
    app.request.add_header(header::AUTHORIZATION, format!("Bearer {token}"));
    Ok(user)
}
