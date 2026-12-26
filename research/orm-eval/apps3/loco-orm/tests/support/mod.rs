#![allow(dead_code)]

use std::future::Future;

use blog::{
    app::App,
    models::{
        comments::Comment,
        posts::{Post, PostInput},
        tags::Tag,
        users::User,
    },
};
use loco_rs::{
    app::Hooks,
    boot::{BootResult, StartMode},
    environment::Environment,
    prelude::*,
    TestServer,
};

/// The test config with a SQLite file of its own per test binary; every boot recreates it.
pub async fn boot() -> BootResult {
    let mut config = App::load_config(&Environment::Test).await.expect("config");
    config.database.uri = format!("sqlite://blog_{}.sqlite?mode=rwc", env!("CARGO_CRATE_NAME"));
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
    let server = TestServer::new(boot.router.clone().expect("router")).expect("test server");
    callback(server, boot.app_context.clone()).await;
}

pub async fn user(db: &Db, name: &str) -> User {
    User::new()
        .name(name)
        .email(format!("{}@example.com", name.to_lowercase()))
        .create(db)
        .await
        .expect("user")
}

pub async fn draft(db: &Db, author: &User, title: &str) -> Post {
    Post::new()
        .author_id(author.id)
        .title(title)
        .content("text")
        .create(db)
        .await
        .expect("post")
}

/// A post published `days_ago` days ago (negative: in the future).
pub async fn post_at(db: &Db, author: &User, title: &str, days_ago: i64) -> Post {
    draft(db, author, title)
        .await
        .change()
        .published_at(Some(db.now() - chrono::Duration::days(days_ago)))
        .update(db)
        .await
        .expect("publish")
}

pub async fn tag(db: &Db, name: &str) -> Tag {
    Tag::new().name(name).create(db).await.expect("tag")
}

pub async fn comment(db: &Db, post: &Post, author: &User, body: &str) -> Comment {
    Comment::new()
        .post_id(post.id)
        .author_id(author.id)
        .body(body)
        .create(db)
        .await
        .expect("comment")
}

pub fn new_post(author: &User, title: &str, tags: &[&str]) -> PostInput {
    PostInput {
        title: title.into(),
        content: "text".into(),
        author_id: author.id.into_inner(),
        tags: tags.iter().map(|t| (*t).into()).collect(),
        publish: true,
    }
}
