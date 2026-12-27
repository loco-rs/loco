//! Test boot with a database of its own: on PostgreSQL (`ORM_PG_URL`) every boot creates one,
//! migrates it through the app's boot and drops it with the returned value.
#![allow(dead_code)]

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
use std::future::Future;
use std::sync::atomic::{AtomicU32, Ordering};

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
                        .run(&admin)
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

/// The test config, with a SQLite file of its own per test binary,
/// so binaries never share a database. On PostgreSQL (`ORM_PG_URL`) every boot gets a database
/// of its own, migrated by the boot and dropped with the returned value.
pub async fn boot_test() -> loco_rs::Result<Booted> {
    let mut config = App::load_config(&Environment::Test).await?;
    let mut pg = None;
    if config.database.uri.starts_with("sqlite:") {
        config.database.uri = format!("sqlite://blog_{}.sqlite?mode=rwc", env!("CARGO_CRATE_NAME"));
    } else {
        let base = config.database.uri.clone();
        let (prefix, _) = base.rsplit_once('/').expect("ORM_PG_URL has a database");
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let name = format!("blog_{}_{n}", std::process::id());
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
    let boot = App::boot(StartMode::ServerOnly, &Environment::Test, config).await?;
    Ok(Booted { boot, pg })
}

pub async fn request<F, Fut>(callback: F)
where
    F: FnOnce(TestServer, AppContext) -> Fut,
    Fut: Future<Output = ()>,
{
    let boot = boot_test().await.expect("boot");
    let server = TestServer::new(boot.router.clone().expect("router")).expect("test server");
    callback(server, boot.app_context.clone()).await;
}

pub async fn user(db: &Db, name: &str) -> User {
    User::new()
        .name(name)
        .email(format!("{}@example.com", name.to_lowercase()))
        .password("secret")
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
