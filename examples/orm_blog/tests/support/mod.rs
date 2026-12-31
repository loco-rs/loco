//! Shared by the test binaries: sample data through the models, a session and its JWT per user.
// Each test binary uses a part of it.
#![allow(dead_code)]

use loco_rs::{
    prelude::*,
    testing::prelude::{boot_test, TestApp},
    TestServer,
};
use orm_blog::{
    app::App,
    models::{
        post::{CreateParams, Post},
        session::Session,
        user::{RegisterParams, User},
    },
};
use std::future::Future;

pub async fn user(name: &str) -> User {
    User::create_with_password(&RegisterParams {
        email: format!("{}@example.com", name.to_lowercase()),
        password: "password".to_string(),
        name: name.to_string(),
    })
    .await
    .expect("create a user")
}

pub async fn draft(author: &User, title: &str, tags: &[&str]) -> Post {
    Post::create_draft(
        author,
        &CreateParams {
            title: title.to_string(),
            body: "one two three".to_string(),
            tags: tags.iter().map(|t| (*t).to_string()).collect(),
        },
    )
    .await
    .expect("create a post")
}

pub async fn published(author: &User, title: &str, tags: &[&str]) -> Post {
    draft(author, title, tags)
        .await
        .publish()
        .await
        .expect("publish")
}

/// Signs `user` in and gives the token.
pub async fn token(ctx: &AppContext, user: &User) -> String {
    let session = Session::start(user, RemoteIP::None, None)
        .await
        .expect("a session");
    session.jwt(ctx).expect("a token")
}

pub fn bearer(token: &str) -> (axum::http::HeaderName, axum::http::HeaderValue) {
    (
        axum::http::header::AUTHORIZATION,
        format!("Bearer {token}").parse().expect("header value"),
    )
}

/// The app on a test database of its own. These tests all create the same users, and on
/// PostgreSQL two open transactions inserting one unique value wait on each other.
pub async fn boot() -> TestApp {
    boot_test::<App>().isolated().await.expect("boot")
}

pub async fn request<F, Fut>(callback: F)
where
    F: FnOnce(TestServer, AppContext) -> Fut,
    Fut: Future<Output = ()>,
{
    let app = boot().await;
    let ctx = app.ctx.clone();
    ctx.db.clone().scope(callback(app.request, ctx)).await;
}

/// Runs a test body on the app's database, for tests that make no requests.
pub async fn with_app<F>(body: F)
where
    F: AsyncFnOnce(&AppContext),
{
    let app = boot().await;
    app.scope(body(&app.ctx)).await;
}
