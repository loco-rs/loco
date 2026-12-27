to: "tests/requests/sessions.rs"
skip_exists: true
message: "Tests for signing in added in `tests/requests/sessions.rs`. Run `cargo test`."
injections:
- into: "tests/requests/mod.rs"
  append: true
  skip_if: "mod sessions;"
  content: "mod sessions;"
---
use {{ pkg_name }}::{
    app::App,
    models::{session::Session, user::User},
};

use loco_rs::testing::prelude::*;
use serde_json::{json, Value};

#[tokio::test]
async fn the_right_password_answers_a_token_that_can_be_revoked() -> Result<()> {
    let app = boot_test::<App>().await?;
    let body = json!({ "email": " Ann@example.com", "password": "password" });
    let res = app.request.post("/api/session").json(&body).await;
    res.assert_status_ok();
    let token = res.json::<Value>()["token"].as_str().expect("a token").to_string();

    let who = app.request.get("/api/session").authorization_bearer(&token).await;
    assert_eq!(who.json::<Value>()["email"], "ann@example.com");

    let res = app.request.delete("/api/session").authorization_bearer(&token).await;
    res.assert_status_ok();
    let who = app.request.get("/api/session").authorization_bearer(&token).await;
    who.assert_status_unauthorized();
    Ok(())
}

#[tokio::test]
async fn a_wrong_password_does_not() -> Result<()> {
    let app = boot_test::<App>().await?;
    for (email, password) in [
        ("ann@example.com", "wrong"),
        ("bob@example.com", "password"),
        ("ann@example.com", ""),
    ] {
        let body = json!({ "email": email, "password": password });
        let res = app.request.post("/api/session").json(&body).await;
        res.assert_status_unauthorized();
    }
    let sessions = app.scope(async { Session::query().count().await }).await?;
    assert_eq!(sessions, 0);
    Ok(())
}

#[tokio::test]
async fn old_sessions_can_be_purged() -> Result<()> {
    let app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?;
    app.scope(Session::start(&ann, RemoteIP::None, None)).await?;
    app.ctx.clock.travel(chrono::Duration::days(20));
    let recent = app.scope(Session::start(&ann, RemoteIP::None, None)).await?;
    app.ctx.clock.travel(chrono::Duration::days(20));

    assert_eq!(app.scope(Session::purge_older_than(30)).await?, 1);
    let left = app.scope(async { Session::query().all().await }).await?;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].token, recent.token);
    Ok(())
}
