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
async fn a_body_it_cannot_read_shows_the_form_again() -> Result<()> {
    let app = boot_test::<App>().await?;
    let res = app.request.post("/passwords").json("not a form").await;
    res.assert_status(StatusCode::FOUND);
    assert_eq!(res.header("location"), "/passwords/new");
    let form = app.request.get("/passwords/new").add_cookies(res.cookies()).await;
    assert!(inertia_page(&form)["props"]["errors"]["base"].is_string());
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
    let res = app.request.patch(&link).json("not a form").await;
    assert_eq!(res.header("location"), format!("{link}/edit").as_str());
    let res = update("new password", "another").await;
    res.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(res.header("location"), format!("{link}/edit").as_str());
    let edit = app.request.get(&format!("{link}/edit")).add_cookies(res.cookies()).await;
    assert!(inertia_page(&edit)["props"]["errors"]["password_confirmation"].is_string());
    let res = update("new password", "new password").await;
    assert_eq!(res.header("location"), "/session/new");

    let ann = app.fixture::<User>("ann").await?;
    assert!(ann.authenticate("new password"));
    let sessions = app.scope(async { Session::query().count().await }).await?;
    assert_eq!(sessions, 0);

    // The link is spent.
    let res = update("third password", "third password").await;
    assert_eq!(res.header("location"), "/passwords/new");
    Ok(())
}

#[tokio::test]
async fn two_requests_with_one_link_set_one_password() -> Result<()> {
    let app = boot_test::<App>().await?;
    // Both requests have found the user before either sets the password.
    let first = app.fixture::<User>("ann").await?;
    let second = app.fixture::<User>("ann").await?;
    app.scope(async {
        assert!(first.reset_password("password one", "password one").await?.is_some());
        assert!(second.reset_password("password two", "password two").await?.is_none());
        let ann = User::find_by_email("ann@example.com").await?.or_404()?;
        assert!(ann.authenticate("password one"));
        Ok(())
    })
    .await
}
