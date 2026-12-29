use reference_spa::{
    app::App,
    jobs::password_reset_job::{PasswordResetArgs, PasswordResetJob},
    models::{session::Session, user::User},
};

use loco_rs::testing::prelude::*;
use serde_json::json;

#[tokio::test]
async fn a_reset_link_is_mailed_to_a_known_address_only() -> Result<()> {
    let app = boot_test::<App>().await?;
    for (email, mails) in [("bob@example.com", 0), ("ann@example.com", 1)] {
        app.clear_enqueued_jobs();
        let res = app
            .request
            .post("/api/passwords")
            .json(&json!({ "email": email }))
            .await;
        res.assert_status_ok();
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
    app.scope(Session::start(&ann, RemoteIP::None, None))
        .await?;
    let token = ann.password_reset_token().expect("a token");

    let update = |password: &str, confirmation: &str| {
        let body = json!({ "password": password, "password_confirmation": confirmation });
        app.request
            .patch(&format!("/api/passwords/{token}"))
            .json(&body)
    };
    let res = update("new password", "another").await;
    res.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    let res = update("new password", "new password").await;
    res.assert_status_ok();

    let ann = app.fixture::<User>("ann").await?;
    assert!(ann.authenticate("new password"));
    let sessions = app.scope(async { Session::query().count().await }).await?;
    assert_eq!(sessions, 0);

    // The link is spent.
    let res = update("third password", "third password").await;
    res.assert_status_not_found();
    Ok(())
}

#[tokio::test]
async fn an_expired_link_sets_no_password() -> Result<()> {
    let app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?;
    let token = ann.password_reset_token().expect("a token");
    app.ctx.clock.travel(chrono::Duration::minutes(16));

    let body = json!({ "password": "new password", "password_confirmation": "new password" });
    let res = app
        .request
        .patch(&format!("/api/passwords/{token}"))
        .json(&body)
        .await;
    res.assert_status_not_found();
    let ann = app.fixture::<User>("ann").await?;
    assert!(ann.authenticate("password"));
    Ok(())
}

#[tokio::test]
async fn two_requests_with_one_link_set_one_password() -> Result<()> {
    let app = boot_test::<App>().await?;
    // Both requests have found the user before either sets the password.
    let first = app.fixture::<User>("ann").await?;
    let second = app.fixture::<User>("ann").await?;
    app.scope(async {
        assert!(first
            .reset_password("password one", "password one")
            .await?
            .is_some());
        assert!(second
            .reset_password("password two", "password two")
            .await?
            .is_none());
        let ann = User::find_by_email("ann@example.com").await?.or_404()?;
        assert!(ann.authenticate("password one"));
        Ok(())
    })
    .await
}
