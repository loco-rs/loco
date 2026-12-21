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
use serial_test::serial;

const EMAIL: &str = "ann@example.com";
const PASSWORD: &str = "correct horse battery";

#[tokio::test]
#[serial]
async fn the_right_password_signs_in() {
    {{ request }}(|mut request, _ctx| async move {
        let ann = User::register(EMAIL, PASSWORD).await.expect("a user");
        let form = [("email", " Ann@example.com"), ("password", PASSWORD), ("return_to", "/mine")];
        let res = request.post("/session").form(&form).await;
        assert_eq!(res.status_code(), StatusCode::SEE_OTHER);
        assert_eq!(res.header("location"), "/mine");

        // The browser holds a session it can end.
        let sessions = Session::filter(Session::user_id.eq(ann.id)).all().await.expect("sessions");
        assert_eq!(sessions.len(), 1);
        request.add_cookies(res.cookies());
        let res = request.post("/session").form(&[("_method", "delete")]).await;
        assert_eq!(res.header("location"), "/session/new");
        assert_eq!(Session::query().count().await.expect("a count"), 0);
    })
    .await;
}

#[tokio::test]
#[serial]
async fn a_wrong_password_does_not() {
    {{ request }}(|request, _ctx| async move {
        User::register(EMAIL, PASSWORD).await.expect("a user");
        for (email, password) in [(EMAIL, "wrong"), ("bob@example.com", PASSWORD), (EMAIL, "")] {
            let form = [("email", email), ("password", password)];
            let res = request.post("/session").form(&form).await;
            assert_eq!(res.header("location"), "/session/new");
        }
        assert_eq!(Session::query().count().await.expect("a count"), 0);
        assert!(request.get("/session/new").await.text().contains("Sign in"));
    })
    .await;
}

#[tokio::test]
#[serial]
async fn ending_a_session_signs_its_browser_out() {
    {{ request }}(|mut request, ctx| async move {
        let ann = User::register(EMAIL, PASSWORD).await.expect("a user");
        let session = Session::start(&ann, RemoteIP::None, None).await.expect("a session");
        sign_in(&mut request, &ctx, session.token.clone()).await.expect("signed in");
        let user = User::find_by_session_id(&ctx, &session.token).await.expect("a lookup");
        assert_eq!(user.map(|u| u.id), Some(ann.id));

        ann.sign_out_everywhere().await.expect("signed out");
        let user = User::find_by_session_id(&ctx, &session.token).await.expect("a lookup");
        assert!(user.is_none());
    })
    .await;
}
