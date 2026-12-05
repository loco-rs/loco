//! Shared by the test binaries: sample data through the models, a JWT per user.
#![allow(dead_code)]

use loco_rs::TestServer;
use loco_rs::{
    app::Hooks,
    boot::{BootResult, StartMode},
    environment::Environment,
    prelude::*,
};
use orm_blog::{
    app::App,
    models::{
        posts::{CreateParams, Post},
        users::{RegisterParams, User},
    },
};
use std::future::Future;

pub async fn user(db: &Db, name: &str) -> User {
    User::create_with_password(
        &RegisterParams {
            email: format!("{}@example.com", name.to_lowercase()),
            password: "password".to_string(),
            name: name.to_string(),
        },
        db,
    )
    .await
    .expect("create a user")
}

pub async fn draft(db: &Db, author: &User, title: &str, tags: &[&str]) -> Post {
    Post::create_draft(
        author,
        &CreateParams {
            title: title.to_string(),
            body: "one two three".to_string(),
            tags: tags.iter().map(|t| (*t).to_string()).collect(),
        },
        db,
    )
    .await
    .expect("create a post")
}

pub async fn published(db: &Db, author: &User, title: &str, tags: &[&str]) -> Post {
    draft(db, author, title, tags)
        .await
        .publish(db)
        .await
        .expect("publish")
}

pub fn token(ctx: &AppContext, user: &User) -> String {
    let jwt = ctx.config.get_jwt_config().expect("jwt config");
    user.generate_jwt(&jwt.secret, jwt.expiration)
        .expect("a token")
}

pub fn bearer(token: &str) -> (axum::http::HeaderName, axum::http::HeaderValue) {
    (
        axum::http::header::AUTHORIZATION,
        format!("Bearer {token}").parse().expect("header value"),
    )
}

/// The test config, with a SQLite file of its own per test binary (`orm_blog_<binary>.sqlite`),
/// so binaries never share a database. PostgreSQL (`ORM_PG_URL`) is used as given.
pub async fn boot() -> BootResult {
    let mut config = App::load_config(&Environment::Test).await.expect("config");
    if config.database.uri.starts_with("sqlite:") {
        config.database.uri = format!(
            "sqlite://orm_blog_{}.sqlite?mode=rwc",
            env!("CARGO_CRATE_NAME")
        );
    }
    App::boot(StartMode::ServerOnly, &Environment::Test, config)
        .await
        .expect("boot")
}

pub async fn request<F, Fut>(callback: F)
where
    F: FnOnce(TestServer, AppContext) -> Fut,
    Fut: Future<Output = ()>,
{
    let boot = boot().await;
    let server = TestServer::new(boot.router.expect("router")).expect("test server");
    callback(server, boot.app_context).await;
}
