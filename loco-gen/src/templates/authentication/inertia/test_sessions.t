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

#[tokio::test]
async fn the_right_password_signs_in() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?;
    let form = serde_json::json!({
        "email": " Ann@example.com",
        "password": "password",
        "return_to": "/mine",
    });
    let res = app.request.post("/session").json(&form).await;
    res.assert_status(StatusCode::FOUND);
    assert_eq!(res.header("location"), "/mine");

    // The browser holds a session it can end.
    let sessions = app
        .scope(async { Session::filter(Session::user_id.eq(ann.id)).all().await })
        .await?;
    assert_eq!(sessions.len(), 1);
    app.request.add_cookies(res.cookies());
    let res = app.request.delete("/session").await;
    res.assert_status(StatusCode::SEE_OTHER);
    assert_eq!(res.header("location"), "/session/new");
    let sessions = app.scope(async { Session::query().count().await }).await?;
    assert_eq!(sessions, 0);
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
        let form = serde_json::json!({ "email": email, "password": password });
        let res = app.request.post("/session").json(&form).await;
        assert_eq!(res.header("location"), "/session/new");
        let res = app.request.get("/session/new").add_cookies(res.cookies()).await;
        let page = inertia_page(&res);
        assert_eq!(page["component"], "sessions/New");
        assert_eq!(page["flash"]["alert"], "Try another email address or password.");
    }
    let sessions = app.scope(async { Session::query().count().await }).await?;
    assert_eq!(sessions, 0);
    Ok(())
}

#[tokio::test]
async fn a_body_it_cannot_read_shows_the_form_again() -> Result<()> {
    let app = boot_test::<App>().await?;
    let res = app.request.post("/session").json("not a form").await;
    res.assert_status(StatusCode::FOUND);
    assert_eq!(res.header("location"), "/session/new");
    let form = app.request.get("/session/new").add_cookies(res.cookies()).await;
    assert!(inertia_page(&form)["props"]["errors"]["base"].is_string());
    Ok(())
}

#[tokio::test]
async fn ending_a_session_signs_its_browser_out() -> Result<()> {
    let mut app = boot_test::<App>().await?;
    let ann = app.fixture::<User>("ann").await?;
    let session = app.scope(Session::start(&ann, RemoteIP::None, None)).await?;
    sign_in(&mut app.request, &app.ctx, session.token.clone()).await?;
    let user = app.scope(User::find_by_session_id(&app.ctx, &session.token)).await?;
    assert_eq!(user.map(|u| u.id), Some(ann.id));

    app.scope(ann.sign_out_everywhere()).await?;
    let user = app.scope(User::find_by_session_id(&app.ctx, &session.token)).await?;
    assert!(user.is_none());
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
