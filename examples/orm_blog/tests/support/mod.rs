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
use std::sync::atomic::{AtomicU32, Ordering};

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

/// A booted app. On PostgreSQL it owns a database made for this boot (`ORM_PG_URL` with the
/// database name replaced), dropped when the value goes out of scope.
pub struct Booted {
    boot: BootResult,
    pg: Option<PgDb>,
}

impl std::ops::Deref for Booted {
    type Target = BootResult;
    fn deref(&self) -> &BootResult {
        &self.boot
    }
}

struct PgDb {
    admin_uri: String,
    name: String,
}

impl Drop for PgDb {
    fn drop(&mut self) {
        let (admin_uri, name) = (self.admin_uri.clone(), self.name.clone());
        // Drop runs inside the test's runtime: do the work on a thread with its own.
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime")
                .block_on(async {
                    let admin = Db::connect(&admin_uri).await.expect("admin connection");
                    let sql = format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)");
                    loco_rs::orm::raw::execute(&sql)
                        .run()
                        .on(&admin)
                        .await
                        .expect("drop the test database");
                    admin.close().await;
                });
        })
        .join()
        .expect("drop thread");
    }
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// The test config, with a SQLite file of its own per test binary (`orm_blog_<binary>.sqlite`),
/// so binaries never share a database. On PostgreSQL (`ORM_PG_URL`) every boot gets a database
/// of its own, migrated by the boot and dropped with the returned value.
pub async fn boot() -> Booted {
    let mut config = App::load_config(&Environment::Test).await.expect("config");
    let mut pg = None;
    if config.database.uri.starts_with("sqlite:") {
        config.database.uri = format!(
            "sqlite://orm_blog_{}.sqlite?mode=rwc",
            env!("CARGO_CRATE_NAME")
        );
    } else {
        let base = config.database.uri.clone();
        let (prefix, _) = base.rsplit_once('/').expect("ORM_PG_URL has a database");
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let name = format!("orm_blog_{}_{n}", std::process::id());
        let uri = format!("{prefix}/{name}");
        loco_rs::db::create(&uri)
            .await
            .expect("create the test database");
        pg = Some(PgDb {
            admin_uri: format!("{prefix}/postgres"),
            name,
        });
        config.database.uri = uri;
    }
    let boot = App::boot(StartMode::ServerOnly, &Environment::Test, config)
        .await
        .expect("boot");
    Booted { boot, pg }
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
