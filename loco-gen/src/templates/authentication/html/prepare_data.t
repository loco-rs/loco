to: "tests/requests/prepare_data.rs"
skip_exists: true
injections:
- into: "tests/requests/mod.rs"
  append: true
  skip_if: "mod prepare_data;"
  content: "#[allow(dead_code)]\nmod prepare_data;"
---
use {{ pkg_name }}::models::{session::Session, user::User};

use loco_rs::testing::prelude::*;

/// Signs the `ann` fixture in: every later request of `app` carries the session.
pub async fn sign_in_ann(app: &mut TestApp) -> Result<User> {
    let user = app.fixture::<User>("ann").await?;
    let session = app.scope(Session::start(&user, RemoteIP::None, None)).await?;
    sign_in(&mut app.request, &app.ctx, session.token).await?;
    Ok(user)
}
