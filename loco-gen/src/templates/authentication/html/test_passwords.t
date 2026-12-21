to: "tests/requests/passwords.rs"
skip_exists: true
message: "Tests for the password reset added in `tests/requests/passwords.rs`."
injections:
- into: "tests/requests/mod.rs"
  append: true
  skip_if: "mod passwords;"
  content: "mod passwords;"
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

#[tokio::test]
#[serial]
async fn a_reset_link_is_mailed_to_a_known_address_only() {
    {{ request }}(|request, ctx| async move {
        User::register(EMAIL, "old password").await.expect("a user");
        for (email, mails) in [("bob@example.com", 0), (EMAIL, 1)] {
            let res = request.post("/passwords").form(&[("email", email)]).await;
            assert_eq!(res.header("location"), "/session/new");
            let sent = ctx.mailer.as_ref().expect("a mailer").deliveries();
            assert_eq!(sent.count, mails, "{email}");
        }
    })
    .await;
}

#[tokio::test]
#[serial]
async fn the_link_sets_a_new_password_once() {
    {{ request }}(|request, _ctx| async move {
        let ann = User::register(EMAIL, "old password").await.expect("a user");
        Session::start(&ann, RemoteIP::None, None).await.expect("a session");
        let token = ann.password_reset_token().expect("a token");
        let link = format!("/passwords/{token}");
        assert_eq!(request.get(&format!("{link}/edit")).await.status_code(), StatusCode::OK);

        let update = |password: &'static str, confirmation: &'static str| {
            request.patch(&link).form(&[("password", password), ("password_confirmation", confirmation)])
        };
        let res = update("new password", "another").await;
        assert_eq!(res.header("location"), format!("{link}/edit").as_str());
        let res = update("new password", "new password").await;
        assert_eq!(res.header("location"), "/session/new");

        let ann = User::find_by_email(EMAIL).await.expect("a lookup").expect("a user");
        assert!(ann.authenticate("new password"));
        assert_eq!(Session::query().count().await.expect("a count"), 0);

        // The link is spent.
        let res = update("third password", "third password").await;
        assert_eq!(res.header("location"), "/passwords/new");
    })
    .await;
}
