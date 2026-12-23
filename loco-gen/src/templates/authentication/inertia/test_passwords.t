to: "tests/requests/passwords.rs"
skip_exists: true
message: "Tests for the password reset added in `tests/requests/passwords.rs`."
injections:
- into: "tests/requests/mod.rs"
  append: true
  skip_if: "mod passwords;"
  content: "mod passwords;"
---
use {{ pkg_name }}::{
    app::App,
    jobs::password_reset_job::{PasswordResetArgs, PasswordResetJob},
    models::{session::Session, user::User},
};

use axum::http::StatusCode;
use loco_rs::testing::prelude::*;

#[tokio::test]
async fn a_reset_link_is_mailed_to_a_known_address_only() -> Result<()> {
    let app = boot_test::<App>().await?;
    for (email, mails) in [("bob@example.com", 0), ("ann@example.com", 1)] {
        app.clear_enqueued_jobs();
        let res = app
            .request
            .post("/passwords")
            .json(&serde_json::json!({ "email": email }))
            .await;
        assert_eq!(res.header("location"), "/session/new");
        app.assert_emails(mails);
        // The request does the same for both: it queues this one job.
        app.assert_enqueued_jobs(1);
        app.assert_enqueued_with::<PasswordResetJob>(&Json(PasswordResetArgs {
            email: email.to_string(),
        }));
    }
    Ok(())
}

#[tokio::test]
async fn the_link_sets_a_new_password_once() -> Result<()> {
    let app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?;
    app.scope(Session::start(&ann, RemoteIP::None, None)).await?;
    let token = ann.password_reset_token().expect("a token");
    let link = format!("/passwords/{token}");
    let res = app.request.get(&format!("{link}/edit")).await;
    res.assert_status(StatusCode::OK);
    assert_eq!(inertia_page(&res)["component"], "passwords/Edit");

    let update = |password: &'static str, confirmation: &'static str| {
        app.request
            .patch(&link)
            .json(&serde_json::json!({
                "password": password,
                "password_confirmation": confirmation,
            }))
    };
    let res = update("new password", "another").await;
    res.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(res.header("location"), format!("{link}/edit").as_str());
    let edit = app.request.get(&format!("{link}/edit")).add_cookies(res.cookies()).await;
    assert!(inertia_page(&edit)["props"]["errors"]["password_confirmation"].is_string());
    let res = update("new password", "new password").await;
    assert_eq!(res.header("location"), "/session/new");

    let ann = app.fixture::<User>("ann").await?;
    assert!(ann.authenticate("new password"));
    assert_eq!(Session::query().count().on(&app.ctx.db).await?, 0);

    // The link is spent.
    let res = update("third password", "third password").await;
    assert_eq!(res.header("location"), "/passwords/new");
    Ok(())
}
