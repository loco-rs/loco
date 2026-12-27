//! The attachment behaviour, on SQLite and on PostgreSQL.

use axum::http::StatusCode;
use tower::ServiceExt;

use super::*;
use crate::{
    app::Hooks,
    boot::{build_router, create_context, drawn_routes},
    controller::RouteSet,
    environment::Environment,
    orm::migrate::prelude::*,
    storage::{drivers::mem, Storage},
    tests_cfg,
};

#[model(crate = crate::orm, table_name = "att_users")]
#[has_one_attached(avatar)]
#[has_many_attached(photos)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
}

#[model(crate = crate::orm, table_name = "att_notes")]
#[has_one_attached(file)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
}

/// Attachments of models named as the generated code names its own, and of any attachment name.
#[allow(dead_code)]
mod any_name {
    macro_rules! attached {
        ($($module:ident $name:ident $word:ident)*) => {$(
            mod $module {
                #[crate::orm::model(crate = crate::orm, table_name = "att_users")]
                #[has_one_attached($word)]
                pub struct $name {
                    pub id: crate::orm::Id<$name>,
                }
                #[crate::orm::model(crate = crate::orm, table_name = "att_users")]
                #[has_many_attached($word)]
                #[belongs_to(up: $name, optional)]
                pub struct Other {
                    pub id: crate::orm::Id<Other>,
                }
            }
        )*};
    }
    attached! {
        a A file b B record c Option name d Result db e Vec record_type f String blob g E value
        h T ctx i Some error j Box storage k S attachment l Attachment files
    }
}

/// The migration `cargo loco generate attachments` writes, plus the models'.
struct Schema1;

impl Change for Schema1 {
    fn change(&self, s: &mut Schema) {
        s.create_table("att_users", |t| {
            t.id();
            t.string("name");
        });
        s.create_table("att_notes", |t| {
            t.id();
            t.string("title");
            t.timestamp("deleted_at").null();
        });
        s.create_table("loco_blobs", |t| {
            t.id();
            t.string("key").index().unique();
            t.string("filename");
            t.string("content_type").null();
            t.text("metadata").null();
            t.bigint("byte_size");
            t.string("checksum").null();
            t.timestamp("created_at");
        });
        s.create_table("loco_attachments", |t| {
            t.id();
            t.string("name");
            t.string("record_type");
            t.string("record_id");
            t.references("blob_id", "loco_blobs").foreign_key(true);
            t.timestamp("created_at");
            t.index(["record_type", "record_id", "name"]);
        });
    }
}

struct App;

impl Hooks for App {
    fn app_name() -> &'static str {
        "attachments"
    }

    fn routes(set: &mut RouteSet) {
        routes(set);
        direct_upload_routes(set);
    }

    async fn after_context(ctx: AppContext) -> Result<AppContext> {
        Ok(ctx
            .into_builder()
            .storage(Storage::single(mem::new()).into())
            .build())
    }

    fn tasks(_tasks: &mut crate::task::Tasks) {}

    fn migrations() -> Migrations {
        Migrations::new().add(20_240_101_000_001, "attachments", Schema1)
    }

    async fn truncate(_ctx: &AppContext) -> Result<()> {
        Ok(())
    }

    async fn seed(_ctx: &AppContext, _path: &std::path::Path) -> Result<()> {
        Ok(())
    }
}

/// Runs `body` against a fresh database.
async fn with_app<F>(url: String, body: F)
where
    F: AsyncFnOnce(AppContext),
{
    let mut config = tests_cfg::config::test_config();
    config.database.uri = url;
    config.database.max_connections = 3;
    let ctx = create_context::<App>(&Environment::Test, config)
        .await
        .expect("context");
    crate::db::cli_migrator(crate::app::object::hooks_of::<App>(), &ctx.db)
        .reset()
        .await
        .expect("migrate");
    ctx.db_scope(|| body(ctx.clone())).await;
}

async fn user(name: &str) -> User {
    User::new()
        .set(User::name, name)
        .create()
        .await
        .expect("user")
}

async fn file_exists(ctx: &AppContext, blob: &Blob) -> bool {
    ctx.storage
        .exists(&path_of(&blob.storage_key))
        .await
        .expect("exists")
}

async fn one_lifecycle(ctx: AppContext) {
    let user = user("a").await;
    assert!(!user.avatar().attached().await.unwrap());
    assert!(user.avatar().blob().await.unwrap().is_none());

    let first = user
        .avatar()
        .attach(Upload::new("me.png", "one"))
        .await
        .unwrap();
    assert_eq!(first.filename, "me.png");
    assert_eq!(first.content_type.as_deref(), Some("image/png"));
    assert_eq!(first.byte_size, 3);
    assert_eq!(first.checksum.as_deref(), Some(checksum(b"one").as_str()));
    assert_eq!(user.avatar().download().await.unwrap().unwrap(), "one");

    // Replacing purges the old blob and its file.
    let second = user
        .avatar()
        .attach(Upload::new("new.png", "two"))
        .await
        .unwrap();
    assert!(!file_exists(&ctx, &first).await);
    assert_eq!(Blob::query().count().await.unwrap(), 1);
    assert_eq!(Attachment::query().count().await.unwrap(), 1);
    assert_eq!(user.avatar().blob().await.unwrap().unwrap().id, second.id);

    // Attaching what is already there changes nothing.
    user.avatar().attach(second.clone()).await.unwrap();
    assert!(file_exists(&ctx, &second).await);

    user.avatar().detach().await.unwrap();
    assert!(!user.avatar().attached().await.unwrap());
    assert!(file_exists(&ctx, &second).await);

    user.avatar().attach(second.clone()).await.unwrap();
    user.avatar().purge().await.unwrap();
    assert!(!file_exists(&ctx, &second).await);
    assert_eq!(Blob::query().count().await.unwrap(), 0);
}

async fn many_and_destroy(ctx: AppContext) {
    let owner = user("a").await;
    let other = user("b").await;
    let one = owner
        .photos()
        .attach(Upload::new("1.txt", "1"))
        .await
        .unwrap();
    let two = owner
        .photos()
        .attach(Upload::new("2.txt", "2"))
        .await
        .unwrap();
    let names: Vec<String> = owner
        .photos()
        .blobs()
        .await
        .unwrap()
        .into_iter()
        .map(|b| b.filename)
        .collect();
    assert_eq!(names, ["1.txt", "2.txt"]);

    // A blob two records hold outlives the first of them.
    other.photos().attach(one.clone()).await.unwrap();
    owner
        .avatar()
        .attach(Upload::new("a.txt", "a"))
        .await
        .unwrap();
    let avatar = owner.avatar().blob().await.unwrap().unwrap();
    owner.destroy().await.unwrap();
    finish_deletes().await;
    assert!(file_exists(&ctx, &one).await);
    assert!(!file_exists(&ctx, &two).await);
    assert!(!file_exists(&ctx, &avatar).await);
    assert_eq!(Attachment::query().count().await.unwrap(), 1);
    assert_eq!(Blob::query().count().await.unwrap(), 1);

    other.photos().purge().await.unwrap();
    assert!(!file_exists(&ctx, &one).await);
}

async fn transactions_and_soft_delete(ctx: AppContext) {
    let owner = user("a").await;
    let kept = owner
        .avatar()
        .attach(Upload::new("keep.txt", "k"))
        .await
        .unwrap();

    // A rolled back block leaves the rows and the file as they were.
    let mut uploaded = None;
    let rolled: orm::Result<()> = orm::transaction(async |_| {
        let blob = owner
            .avatar()
            .attach(Upload::new("lost.txt", "l"))
            .await
            .expect("attach");
        uploaded = Some(blob);
        Err(orm::Error::Configuration("stop".to_string()))
    })
    .await;
    assert!(rolled.is_err());
    finish_deletes().await;
    assert!(file_exists(&ctx, &kept).await);
    assert!(!file_exists(&ctx, &uploaded.unwrap()).await);
    assert_eq!(owner.avatar().blob().await.unwrap().unwrap().id, kept.id);

    let rolled: orm::Result<()> = orm::transaction(async |_| {
        owner.clone().destroy().await?;
        Err(orm::Error::Configuration("stop".to_string()))
    })
    .await;
    assert!(rolled.is_err());
    finish_deletes().await;
    assert!(file_exists(&ctx, &kept).await);
    assert!(owner.avatar().attached().await.unwrap());

    let note = Note::new().set(Note::title, "n").create().await.unwrap();
    let blob = note.file().attach(Upload::new("n.txt", "n")).await.unwrap();
    note.clone().destroy().await.unwrap();
    finish_deletes().await;
    assert!(file_exists(&ctx, &blob).await);
    assert!(note.file().attached().await.unwrap());

    // Unattached blobs are swept, attached ones stay.
    let orphan = Blob::create_and_upload(Upload::new("o.txt", "o"))
        .await
        .unwrap();
    assert_eq!(
        purge_unattached(Duration::from_secs(3600)).await.unwrap(),
        0
    );
    ctx.clock.travel(chrono::Duration::hours(2));
    assert_eq!(
        purge_unattached(Duration::from_secs(3600)).await.unwrap(),
        1
    );
    assert!(!file_exists(&ctx, &orphan).await);
    ctx.clock.travel_back();
}

/// Inside a test's rolled-back transaction, files still go when Rails would
/// remove them.
async fn pinned_test_database(ctx: AppContext) {
    // As the test harness boots an app.
    let mut pinned = ctx.clone();
    pinned.db = ctx.db.pinned().await.unwrap();
    pinned
        .db_scope(|| async {
            let owner = user("a").await;
            let first = owner
                .avatar()
                .attach(Upload::new("1.txt", "1"))
                .await
                .unwrap();
            let second = owner
                .avatar()
                .attach(Upload::new("2.txt", "2"))
                .await
                .unwrap();
            finish_deletes().await;
            assert!(!file_exists(&ctx, &first).await);
            owner.destroy().await.unwrap();
            finish_deletes().await;
            assert!(!file_exists(&ctx, &second).await);
        })
        .await;
}

async fn send(
    router: &axum::Router,
    request: axum::http::Request<axum::body::Body>,
) -> (StatusCode, axum::http::HeaderMap, bytes::Bytes) {
    let response = router.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    (status, headers, body)
}

fn get(uri: &str) -> axum::http::Request<axum::body::Body> {
    axum::http::Request::get(uri)
        .body(axum::body::Body::empty())
        .unwrap()
}

async fn serving(ctx: AppContext) {
    let router = build_router::<App>(drawn_routes::<App>(), ctx.clone(), axum::Router::new())
        .expect("router");
    let owner = user("a").await;
    let url = owner.avatar().url(&ctx).unwrap();
    assert_eq!(send(&router, get(&url)).await.0, StatusCode::NOT_FOUND);

    let blob = owner
        .avatar()
        .attach(Upload::new("p<i>c \"é\".html", "<b>").content_type("text/html; charset=utf-8"))
        .await
        .unwrap();
    let (status, headers, _) = send(&router, get(&url)).await;
    assert_eq!(status, StatusCode::FOUND);
    let location = headers["location"].to_str().unwrap().to_string();
    assert_eq!(location, blob.url(&ctx).unwrap());
    let (status, headers, body) = send(&router, get(&location)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "<b>");
    assert_eq!(headers["content-type"], "application/octet-stream");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert!(headers["content-disposition"]
        .to_str()
        .unwrap()
        .starts_with("attachment; "));

    let png = owner
        .avatar()
        .attach(Upload::new("p.png", "png"))
        .await
        .unwrap();
    let (_, headers, _) = send(&router, get(&png.url(&ctx).unwrap())).await;
    assert_eq!(headers["content-type"], "image/png");
    assert!(headers["content-disposition"]
        .to_str()
        .unwrap()
        .starts_with("inline; "));

    // A URL's token reads; it does not attach.
    let token = png.url(&ctx).unwrap();
    let token = token.split('/').nth(4).unwrap().to_string();
    let thief = user("b").await;
    assert!(thief.avatar().attach(token).await.is_err());
    assert_eq!(
        send(&router, get("/loco/storage/blobs/nope/x")).await.0,
        StatusCode::NOT_FOUND
    );
}

/// Whoever has one of these URLs can read or write the file.
#[test]
fn the_log_hides_the_signed_part_of_every_path() {
    let mut set = RouteSet::new();
    routes(&mut set);
    direct_upload_routes(&mut set);
    let filter = crate::logger::filter::ParameterFilter::default();
    let table = format!("{set:?}");
    let params: Vec<&str> = table
        .split('{')
        .filter_map(|rest| rest.split_once('}'))
        .map(|(name, _)| name)
        .filter(|name| name.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
        .collect();
    assert_eq!(params.len(), 4, "{table}");
    for name in params {
        assert!(name == "filename" || filter.matches(name), "{name}");
    }
}

/// A browser takes the last type of a list, and runs a script for any of its
/// old names, also when the answer is a download.
async fn no_scripts(ctx: AppContext) {
    let router = build_router::<App>(drawn_routes::<App>(), ctx.clone(), axum::Router::new())
        .expect("router");
    let owner = user("a").await;
    for (declared, served, shown) in [
        (
            "application/pdf;x,text/html",
            "application/octet-stream",
            "attachment; ",
        ),
        (
            "image/png;x,text/html",
            "application/octet-stream",
            "attachment; ",
        ),
        (
            "text/plain;x,text/javascript",
            "application/octet-stream",
            "attachment; ",
        ),
        (
            "application/ecmascript",
            "application/octet-stream",
            "attachment; ",
        ),
        (
            "application/x-javascript",
            "application/octet-stream",
            "attachment; ",
        ),
        (
            "Text/JScript; charset=utf-8",
            "application/octet-stream",
            "attachment; ",
        ),
        (
            "text/javascript1.5",
            "application/octet-stream",
            "attachment; ",
        ),
        (
            "text/livescript",
            "application/octet-stream",
            "attachment; ",
        ),
        ("Image/PNG; a=b", "image/png", "inline; "),
        (
            "text/plain; charset=utf-8",
            "text/plain; charset=utf-8",
            "attachment; ",
        ),
    ] {
        let upload = Upload::new("a", "alert(1)").content_type(declared);
        let blob = owner.avatar().attach(upload).await.unwrap();
        let (status, headers, _) = send(&router, get(&blob.url(&ctx).unwrap())).await;
        assert_eq!(status, StatusCode::OK, "{declared}");
        assert_eq!(headers["content-type"], served, "{declared}");
        let disposition = headers["content-disposition"].to_str().unwrap();
        assert!(disposition.starts_with(shown), "{declared}: {disposition}");
    }
}

async fn direct_upload(ctx: AppContext) {
    let router = build_router::<App>(drawn_routes::<App>(), ctx.clone(), axum::Router::new())
        .expect("router");
    let declare = serde_json::json!({"blob": {
        "filename": "../up.txt",
        "byte_size": 5,
        "checksum": checksum(b"hello"),
        "content_type": "text/plain",
    }});
    let post = axum::http::Request::post("/loco/storage/direct_uploads")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(declare.to_string()))
        .unwrap();
    let (status, _, body) = send(&router, post).await;
    assert_eq!(status, StatusCode::OK, "{body:?}");
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(answer["filename"], "up.txt");
    let signed_id = answer["signed_id"].as_str().unwrap().to_string();
    let url = answer["direct_upload"]["url"].as_str().unwrap().to_string();

    // Not attachable before the file is there.
    let owner = user("a").await;
    assert!(owner.avatar().attach(signed_id.as_str()).await.is_err());

    let put = |data: &'static str| {
        axum::http::Request::put(&url)
            .header("content-type", "text/plain")
            .body(axum::body::Body::from(data))
            .unwrap()
    };
    assert_eq!(send(&router, put("HELLO")).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(
        send(&router, put("too long")).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(send(&router, put("hello")).await.0, StatusCode::NO_CONTENT);
    assert_eq!(send(&router, put("hello")).await.0, StatusCode::BAD_REQUEST);

    owner.avatar().attach(signed_id).await.unwrap();
    assert_eq!(owner.avatar().download().await.unwrap().unwrap(), "hello");

    // The storage service may serve the file itself, so it gets no list of types.
    let mut listed = declare;
    listed["blob"]["content_type"] = "image/png;x,text/html".into();
    let post = axum::http::Request::post("/loco/storage/direct_uploads")
        .header("content-type", "application/json")
        .body(axum::body::Body::from(listed.to_string()))
        .unwrap();
    let (_, _, body) = send(&router, post).await;
    let answer: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(answer["content_type"], "application/octet-stream");
}

/// `TestApp::scope` puts this app's storage in scope, not the last booted one.
#[tokio::test]
#[serial_test::serial(attachments)]
async fn a_test_apps_scope_uses_its_own_storage() {
    let boot = || {
        let mut config = tests_cfg::config::test_config();
        config.database.auto_migrate = true;
        crate::testing::app::boot_test::<App>().config(config)
    };
    let app = boot().await.unwrap();
    // Another app booted since, as a parallel test would.
    let _other = boot().await.unwrap();
    app.scope(async {
        let blob = Blob::create_and_upload(Upload::new("a.txt", "a"))
            .await
            .unwrap();
        assert!(file_exists(&app.ctx, &blob).await);
    })
    .await;
}

/// `ctx.db.scope(..)`, the way to name a database outside a request, finds
/// that app's storage; outside every scope there is none.
#[tokio::test]
#[serial_test::serial(attachments)]
async fn the_database_scope_finds_its_apps_storage() {
    let boot = || async {
        let mut config = tests_cfg::config::test_config();
        config.database.uri = "sqlite::memory:".to_string();
        create_context::<App>(&Environment::Test, config)
            .await
            .unwrap()
    };
    let ctx = boot().await;
    let other = boot().await;
    for app in [&ctx, &other] {
        crate::db::cli_migrator(crate::app::object::hooks_of::<App>(), &app.db)
            .up()
            .await
            .unwrap();
    }
    ctx.db
        .scope(async {
            let blob = Blob::create_and_upload(Upload::new("a.txt", "a"))
                .await
                .unwrap();
            assert!(file_exists(&ctx, &blob).await);
            assert!(!file_exists(&other, &blob).await);
        })
        .await;
    assert!(Blob::create_and_upload(Upload::new("b.txt", "b"))
        .await
        .is_err());
}

macro_rules! on_both {
    ($($name:ident),*) => {
        #[cfg(feature = "sqlite")]
        mod sqlite {
            $(
                #[tokio::test]
                #[serial_test::serial(attachments)]
                async fn $name() {
                    let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
                    let url = format!("sqlite://{}/db.sqlite?mode=rwc", dir.root.display());
                    super::with_app(url, super::$name).await;
                }
            )*
        }

        #[cfg(feature = "postgres")]
        mod postgres {
            $(
                #[tokio::test]
                #[serial_test::serial(attachments)]
                async fn $name() {
                    let (url, _guard) = crate::tests_cfg::postgres::setup_postgres_database().await;
                    super::with_app(url, super::$name).await;
                }
            )*
        }
    };
}

/// An app's test runs on a thread with the default stack, not this repository's.
#[cfg(feature = "sqlite")]
#[test]
#[serial_test::serial(attachments)]
fn a_default_thread_stack_is_enough() {
    let dir = tree_fs::TreeBuilder::default().drop(true).create().unwrap();
    let url = format!("sqlite://{}/db.sqlite?mode=rwc", dir.root.display());
    std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(with_app(url, many_and_destroy));
        })
        .unwrap()
        .join()
        .unwrap();
}

on_both!(
    one_lifecycle,
    many_and_destroy,
    transactions_and_soft_delete,
    serving,
    no_scripts,
    direct_upload,
    pinned_test_database
);

/// Handlers and jobs need `Send` futures.
#[allow(dead_code)]
fn futures_are_send(ctx: &AppContext, user: User, blob: Blob) {
    fn send<T: Send>(_: T) {}
    send(user.avatar().attach(Upload::new("a", "b")));
    send(user.avatar().purge());
    send(user.avatar().download());
    send(user.photos().attach("signed"));
    send(user.photos().blobs());
    send(user.photos().detach());
    send(blob.clone().purge());
    send(blob.service_url(ctx, Duration::from_secs(1)));
    send(purge_unattached(Duration::from_secs(1)));
    send(user.destroy());
}
