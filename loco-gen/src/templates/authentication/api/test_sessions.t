to: "tests/requests/sessions.rs"
skip_exists: true
message: "Tests for signing in added in `tests/requests/sessions.rs`. Run `cargo test`."
injections:
- into: "tests/requests/mod.rs"
  append: true
  skip_if: "mod sessions;"
  content: "mod sessions;"
---
use axum::http::StatusCode;
use {{ pkg_name }}::models::{session::Session, user::User};
{%- if support %}
use crate::support::request;
{%- else %}
use {{ pkg_name }}::app::App;
{%- endif %}
use loco_rs::{prelude::*, testing::prelude::*};
use serde_json::{json, Value};
use serial_test::serial;

const EMAIL: &str = "ann@example.com";
const PASSWORD: &str = "correct horse battery";

#[tokio::test]
#[serial]
async fn the_right_password_answers_a_token_that_can_be_revoked() {
    {{ request }}(|request, _ctx| async move {
        User::register(EMAIL, PASSWORD).await.expect("a user");
        let body = json!({ "email": " Ann@example.com", "password": PASSWORD });
        let res = request.post("/api/session").json(&body).await;
        assert_eq!(res.status_code(), StatusCode::OK);
        let token = res.json::<Value>()["token"].as_str().expect("a token").to_string();

        let who = request.get("/api/session").authorization_bearer(&token).await;
        assert_eq!(who.json::<Value>()["email"], EMAIL);

        let res = request.delete("/api/session").authorization_bearer(&token).await;
        assert_eq!(res.status_code(), StatusCode::OK);
        let who = request.get("/api/session").authorization_bearer(&token).await;
        assert_eq!(who.status_code(), StatusCode::UNAUTHORIZED);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_wrong_password_does_not() {
    {{ request }}(|request, _ctx| async move {
        User::register(EMAIL, PASSWORD).await.expect("a user");
        for (email, password) in [(EMAIL, "wrong"), ("bob@example.com", PASSWORD), (EMAIL, "")] {
            let body = json!({ "email": email, "password": password });
            let res = request.post("/api/session").json(&body).await;
            assert_eq!(res.status_code(), StatusCode::UNAUTHORIZED);
        }
        assert_eq!(Session::query().count().await.expect("a count"), 0);
    })
    .await;
}
