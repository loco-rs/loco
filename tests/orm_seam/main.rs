//! The loco-orm seam: a minimal app with one model and one migration booted
//! through `create_app`, then driven through HTTP handlers.
//!
//! Runs on SQLite always and on PostgreSQL when `ORM_PG_URL` is set (a database of its
//! own is created for each test and dropped after it).
#![cfg(loco_db)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod callback_context;
mod convert_sqlite_values;
mod cut_short;
mod dump;
mod isolation;
mod key_rotation;
mod loco_1;
mod mistakes;
mod own_database;
mod pg_types;
mod pretty_backtrace;
mod rights;
mod schema_dump;
mod send_futures;

use std::path::Path as FsPath;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use loco_orm::error::Op;
use loco_orm::migrate::{Change, MigrationState, Migrations, Schema};
use loco_rs::{
    app::{AppContext, Hooks, Initializer},
    boot::{create_app, BootResult, StartMode},
    config::{Config, ValidationResponse},
    controller::RouteSet,
    db,
    environment::Environment,
    prelude::*,
    task::Tasks,
    tests_cfg::config::test_config,
    TestServer,
};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- the app

#[model(table_name = "seam_notes")]
#[derive(Deserialize)]
pub struct Note {
    pub id: Id<Note>,
    pub slug: String,
    #[validate(length(minimum = 2))]
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "seam_users")]
pub struct SeamUser {
    pub id: Id<SeamUser>,
    pub pid: String,
    pub api_key: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[async_trait]
impl SessionUser for SeamUser {
    async fn find_by_session_id(ctx: &AppContext, pid: &str) -> Result<Option<Self>> {
        Ok(Self::find_by(Self::pid.eq(pid)).on(&ctx.db).await?)
    }

    async fn find_by_api_key(ctx: &AppContext, api_key: &str) -> Result<Option<Self>> {
        Ok(Self::find_by(Self::api_key.eq(api_key)).on(&ctx.db).await?)
    }
}

pub struct CreateUsers;
impl Change for CreateUsers {
    fn change(&self, s: &mut Schema) {
        s.create_table("seam_users", |t| {
            t.id();
            t.string("pid").unique();
            t.string("api_key").unique();
            t.timestamps();
        });
    }
}

pub struct CreateNotes;
impl Change for CreateNotes {
    fn change(&self, s: &mut Schema) {
        s.create_table("seam_notes", |t| {
            t.id();
            t.string("slug").unique();
            t.string("title");
            t.timestamps();
        });
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct NoteParams {
    slug: String,
    title: String,
}

#[derive(Debug, Serialize)]
struct NoteView {
    id: i64,
    slug: String,
    title: String,
}

impl From<Note> for NoteView {
    fn from(note: Note) -> Self {
        Self {
            id: note.id.into_inner(),
            slug: note.slug,
            title: note.title,
        }
    }
}

async fn create(State(ctx): State<AppContext>, Json(p): Json<NoteParams>) -> Result<Response> {
    let note = Note::new()
        .set(Note::slug, p.slug)
        .set(Note::title, p.title)
        .create()
        .on(&ctx.db)
        .await?;
    Ok((StatusCode::CREATED, Json(NoteView::from(note))).into_response())
}

async fn show(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    // `?` turns `orm::Error::NotFound` into the 404 response.
    let note = Note::find(id).on(&ctx.db).await?;
    Ok(Json(NoteView::from(note)).into_response())
}

// A handler that goes through the model error type, as the starter's `User` finders do.
async fn show_model(State(ctx): State<AppContext>, Path(id): Path<i64>) -> Result<Response> {
    let note: ModelResult<Note> = Note::find(id).on(&ctx.db).await.map_err(ModelError::from);
    Ok(Json(NoteView::from(note?)).into_response())
}

// Finds by a text from the body, through the model error type.
async fn by_slug(State(ctx): State<AppContext>, Json(p): Json<NoteParams>) -> Result<Response> {
    let note: ModelResult<Option<Note>> = Note::query()
        .filter(Note::slug.eq(p.slug))
        .first()
        .on(&ctx.db)
        .await
        .map_err(ModelError::from);
    let note = note?.ok_or(loco_rs::Error::NotFound)?;
    Ok(Json(NoteView::from(note)).into_response())
}

// The `Db` is also a plain axum state.
async fn count(State(db): State<Db>) -> Result<Response> {
    let n = Note::query().count().on(&db).await?;
    Ok(Json(serde_json::json!({ "count": n })).into_response())
}

// A loco-orm page becomes the response envelope with `.into()`.
async fn page(State(ctx): State<AppContext>, Path(page): Path<u64>) -> Result<Response> {
    let page = Note::query()
        .order(Note::id)
        .paginate(page, 2)
        .on(&ctx.db)
        .await?;
    let pager: Pager<Vec<Note>> = page.into();
    Ok(Json(Pager::new(
        pager
            .results
            .into_iter()
            .map(NoteView::from)
            .collect::<Vec<_>>(),
        pager.info,
    ))
    .into_response())
}

async fn me(CurrentUser(user): CurrentUser<SeamUser>) -> Result<Response> {
    format::json(serde_json::json!({ "pid": user.pid }))
}

pub struct SeamApp;

impl Hooks for SeamApp {
    fn app_name() -> &'static str {
        "orm_seam"
    }

    async fn boot(
        mode: StartMode,
        environment: &Environment,
        config: Config,
    ) -> Result<BootResult> {
        create_app::<Self>(mode, environment, config).await
    }

    async fn initializers(_ctx: &AppContext) -> Result<Vec<Box<dyn Initializer>>> {
        Ok(vec![])
    }

    fn routes(routes: &mut RouteSet) {
        routes.scope("/notes", |notes| {
            notes.post("/", create);
            notes.post("/by_slug", by_slug);
            notes.get("/count", count);
            notes.get("/{id}", show);
            notes.get("/{id}/model", show_model);
            notes.get("/page/{page}", page);
        });
        routes.post("/stuck/{slug}", cut_short::stuck);
        routes.get("/me", me);
    }

    fn tasks(tasks: &mut Tasks) {
        tasks.register(MakeNote);
        tasks.register(cut_short::LeaveOpen);
    }

    fn jobs(jobs: &mut loco_rs::jobs::Jobs) {
        jobs.register::<MakeNoteJob>();
    }

    fn migrations() -> loco_orm::migrate::Migrations {
        Migrations::new()
            .add(20_240_101_000_001, "create_notes", CreateNotes)
            .add(20_240_101_000_002, "create_users", CreateUsers)
    }

    async fn truncate(ctx: &AppContext) -> Result<()> {
        db::truncate::<Note>(&ctx.db).await?;
        Ok(())
    }

    async fn seed(ctx: &AppContext, path: &FsPath) -> Result<()> {
        if ctx.shared_store.contains::<SeedsANote>() {
            Note::new()
                .set(Note::slug, "seeded")
                .set(Note::title, path.display().to_string())
                .create()
                .await?;
        }
        Ok(())
    }
}

/// In the shared store: `SeamApp::seed` creates a note.
struct SeedsANote;

/// Creates a note with the slug it is given.
struct MakeNoteJob;

impl loco_rs::jobs::Job for MakeNoteJob {
    type Args = loco_rs::jobs::Json<String>;

    async fn perform(_ctx: &AppContext, loco_rs::jobs::Json(slug): Self::Args) -> Result<()> {
        Note::new()
            .set(Note::slug, slug)
            .set(Note::title, "From a job")
            .create()
            .await?;
        Ok(())
    }
}

/// `cargo loco task make_note slug:<slug>`.
struct MakeNote;

impl loco_rs::task::Task for MakeNote {
    fn task(&self) -> loco_rs::task::TaskInfo {
        loco_rs::task::TaskInfo {
            name: "make_note".to_string(),
            detail: "Creates a note".to_string(),
        }
    }

    async fn run(&self, _ctx: &AppContext, vars: &loco_rs::task::Vars) -> Result<()> {
        Note::new()
            .set(Note::slug, vars.cli_arg("slug")?)
            .set(Note::title, "From a task")
            .create()
            .await?;
        Ok(())
    }
}

#[cfg(feature = "mailer")]
struct SeamMailer;

#[cfg(feature = "mailer")]
impl loco_rs::mailer::Mailer for SeamMailer {}

// ---------------------------------------------------------------- harness

#[derive(Clone, Copy, Debug)]
enum Dialect {
    Sqlite,
    Postgres,
}

/// One database for one test, dropped (a file removed, a database dropped) at the end.
struct TestDb {
    uri: String,
    cleanup: Cleanup,
}

enum Cleanup {
    File(std::path::PathBuf),
    Postgres { admin_uri: String, name: String },
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

impl TestDb {
    async fn new(dialect: Dialect) -> Option<Self> {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let unique = format!("orm_seam_{}_{n}", std::process::id());
        match dialect {
            Dialect::Sqlite => {
                let path = std::env::temp_dir().join(format!("{unique}.db"));
                Some(Self {
                    uri: format!("sqlite://{}?mode=rwc", path.display()),
                    cleanup: Cleanup::File(path),
                })
            }
            Dialect::Postgres => {
                let base = std::env::var("ORM_PG_URL").ok()?;
                let (prefix, _) = base.rsplit_once('/').expect("ORM_PG_URL has a database");
                let uri = format!("{prefix}/{unique}");
                db::create(&uri).await.expect("create the seam database");
                Some(Self {
                    uri,
                    cleanup: Cleanup::Postgres {
                        admin_uri: format!("{prefix}/postgres"),
                        name: unique,
                    },
                })
            }
        }
    }

    fn config(&self) -> Config {
        let mut config = test_config();
        config.database.uri = self.uri.clone();
        config.database.min_connections = 1;
        config.database.max_connections = 4;
        config.database.connect_timeout = 5000;
        config.database.auto_migrate = true;
        config.auth = Some(
            serde_yaml::from_str(
                "jwt:\n  secret: c2VhbS1zZWNyZXQ=\n  expiration: 3600\nstrategies: [jwt, api_key]",
            )
            .unwrap(),
        );
        config.errors.validation_response = ValidationResponse::UnprocessableEntity;
        config
    }

    async fn drop_db(self) {
        match self.cleanup {
            Cleanup::File(path) => {
                let _ = std::fs::remove_file(&path);
                let _ = std::fs::remove_file(format!("{}-wal", path.display()));
                let _ = std::fs::remove_file(format!("{}-shm", path.display()));
            }
            Cleanup::Postgres { admin_uri, name } => {
                let admin = Db::connect(&admin_uri).await.expect("admin connection");
                let sql = format!("DROP DATABASE IF EXISTS \"{name}\" WITH (FORCE)");
                loco_orm::raw::execute(&sql)
                    .run()
                    .on(&admin)
                    .await
                    .expect("drop");
                admin.close().await;
            }
        }
    }
}

/// Boots the app (auto-migrating) and gives a test server over its router.
async fn boot(db: &TestDb) -> (AppContext, TestServer) {
    let boot = SeamApp::boot(StartMode::ServerOnly, &Environment::Test, db.config())
        .await
        .expect("boot");
    let server = TestServer::new(boot.router.expect("a router")).expect("test server");
    (boot.app_context, server)
}

/// Runs `body` on every dialect that is available; the PostgreSQL leg needs `ORM_PG_URL`.
async fn on_each_dialect<F, Fut>(body: F)
where
    F: Fn(TestDb) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        match TestDb::new(dialect).await {
            Some(db) => body(db).await,
            None => eprintln!("skipping {dialect:?}: ORM_PG_URL is not set"),
        }
    }
}

/// [`on_each_dialect`] with two databases of the dialect.
async fn on_each_dialect_pair<F, Fut>(body: F)
where
    F: Fn(TestDb, TestDb) -> Fut,
    Fut: std::future::Future<Output = ()>,
{
    for dialect in [Dialect::Sqlite, Dialect::Postgres] {
        match (TestDb::new(dialect).await, TestDb::new(dialect).await) {
            (Some(a), Some(b)) => body(a, b).await,
            _ => eprintln!("skipping {dialect:?}: ORM_PG_URL is not set"),
        }
    }
}

// ---------------------------------------------------------------- tests

#[tokio::test]
async fn boot_migrates_and_serves_a_request() {
    on_each_dialect(|test_db| async move {
        let (ctx, server) = boot(&test_db).await;

        // The boot ran `Hooks::migrations()` because `auto_migrate` is on.
        let rows = db::status::<SeamApp>(&ctx.db).await.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].state, MigrationState::Applied);
        assert_eq!(rows[0].name, "create_notes");

        // CRUD through handlers.
        let created = server
            .post("/notes")
            .json(&serde_json::json!({"slug": "hello", "title": "Hello"}))
            .await;
        assert_eq!(created.status_code(), StatusCode::CREATED);
        let body: serde_json::Value = created.json();
        let id = body["id"].as_i64().unwrap();
        assert_eq!(body["slug"], "hello");

        let shown = server.get(&format!("/notes/{id}")).await;
        assert_eq!(shown.status_code(), StatusCode::OK);
        assert_eq!(shown.json::<serde_json::Value>()["title"], "Hello");

        // `State<Db>` works through `FromRef`.
        let counted: serde_json::Value = server.get("/notes/count").await.json();
        assert_eq!(counted["count"], 1);

        // A second `up` is a no-op, `redo` replays the migration on an empty table.
        db::migrate::<SeamApp>(&ctx.db).await.unwrap();
        db::redo::<SeamApp>(&ctx.db, 2).await.unwrap();
        assert_eq!(Note::query().count().on(&ctx.db).await.unwrap(), 0);

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn orm_errors_answer_with_their_status() {
    on_each_dialect(|test_db| async move {
        let (ctx, server) = boot(&test_db).await;

        // NotFound → 404, directly and through ModelError.
        for path in ["/notes/999", "/notes/999/model"] {
            let res = server.get(path).await;
            assert_eq!(res.status_code(), StatusCode::NOT_FOUND, "{path}");
            assert_eq!(res.json::<serde_json::Value>()["error"], "not_found");
        }

        // Validation → 422 (`errors.validation_response: unprocessable_entity`), with the
        // field and a code.
        let res = server
            .post("/notes")
            .json(&serde_json::json!({"slug": "short", "title": "x"}))
            .await;
        assert_eq!(res.status_code(), StatusCode::UNPROCESSABLE_ENTITY);
        let body: serde_json::Value = res.json();
        assert_eq!(body["error"], "unprocessable_entity");
        assert!(body["errors"]["title"][0]
            .as_str()
            .unwrap()
            .contains("too short"));

        // UniqueViolation (a unique index, no `#[validate(uniqueness)]`) → 409.
        let params = serde_json::json!({"slug": "dup", "title": "First"});
        assert_eq!(
            server.post("/notes").json(&params).await.status_code(),
            StatusCode::CREATED
        );
        let res = server.post("/notes").json(&params).await;
        assert_eq!(res.status_code(), StatusCode::CONFLICT);
        assert_eq!(res.json::<serde_json::Value>()["error"], "conflict");

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// A NUL in a text value: PostgreSQL cannot store it, which is the client's mistake (400);
/// SQLite can, so the note is created.
#[tokio::test]
async fn a_nul_in_a_text_value_is_a_bad_request() {
    on_each_dialect(|test_db| async move {
        let (ctx, server) = boot(&test_db).await;
        let postgres = test_db.uri.starts_with("postgres");

        let res = server
            .post("/notes")
            .json(&serde_json::json!({"slug": "nul", "title": "one\0two"}))
            .await;
        if postgres {
            assert_eq!(res.status_code(), StatusCode::BAD_REQUEST);
            assert_eq!(res.json::<serde_json::Value>()["error"], "bad_request");
        } else {
            assert_eq!(res.status_code(), StatusCode::CREATED);
            assert_eq!(res.json::<serde_json::Value>()["title"], "one\0two");
        }

        // The same in a condition, as a sign-in looks its email up.
        let res = server
            .post("/notes/by_slug")
            .json(&serde_json::json!({"slug": "a\0b", "title": ""}))
            .await;
        let expected = if postgres {
            StatusCode::BAD_REQUEST
        } else {
            StatusCode::NOT_FOUND
        };
        assert_eq!(res.status_code(), expected);

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// A page number past every row, up to the largest a query string can hold, is an empty page.
#[tokio::test]
async fn a_huge_page_number_is_an_empty_page() {
    on_each_dialect(|test_db| async move {
        let (ctx, server) = boot(&test_db).await;
        server
            .post("/notes")
            .json(&serde_json::json!({"slug": "only", "title": "Only"}))
            .await;

        for page in ["2", "9223372036854775807", "18446744073709551615"] {
            let res = server.get(&format!("/notes/page/{page}")).await;
            assert_eq!(res.status_code(), StatusCode::OK, "page {page}");
            let body: serde_json::Value = res.json();
            assert_eq!(body["results"], serde_json::json!([]), "page {page}");
            assert_eq!(body["pagination"]["total_items"], 1, "page {page}");
        }

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

async fn status_of(err: impl Into<loco_rs::Error>) -> (StatusCode, serde_json::Value) {
    let response = err.into().into_response();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&body).unwrap_or_default())
}

#[tokio::test]
async fn every_orm_error_maps_to_a_status() {
    use loco_orm::Error as E;

    let table: Vec<(E, StatusCode, &str)> = vec![
        (
            E::NotFound {
                model: "Note",
                lookup: None,
            },
            StatusCode::NOT_FOUND,
            "not_found",
        ),
        (
            E::UniqueViolation(Box::default()),
            StatusCode::CONFLICT,
            "conflict",
        ),
        (
            E::Stale {
                model: "Note",
                key: "1".into(),
                action: "update",
            },
            StatusCode::CONFLICT,
            "stale",
        ),
        (
            E::Aborted {
                model: "Note",
                operation: Op::Create,
            },
            StatusCode::UNPROCESSABLE_ENTITY,
            "aborted",
        ),
        (
            E::InvalidText {
                message: "x".into(),
            },
            StatusCode::BAD_REQUEST,
            "bad_request",
        ),
        (
            E::UnstorableValue {
                column: Some("title".into()),
                message: "x".into(),
            },
            StatusCode::BAD_REQUEST,
            "bad_request",
        ),
        // The app has no validation of the length: its mistake, a 500 as in Rails.
        (
            E::ValueTooLong {
                column: Some("title".into()),
                message: "x".into(),
            },
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_server_error",
        ),
        (
            E::Deadlock,
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_server_error",
        ),
        (
            E::PoolTimeout {
                timeout: std::time::Duration::from_secs(1),
                waited: std::time::Duration::from_secs(1),
                pool: loco_orm::error::NamedPool::default(),
            },
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_server_error",
        ),
        (
            E::Configuration("x".into()),
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_server_error",
        ),
    ];
    for (err, status, code) in table {
        let label = format!("{err:?}");
        // Straight from the ORM, and wrapped in the model error type.
        let (got, body) = status_of(err.clone()).await;
        assert_eq!(
            (got, body["error"].as_str().unwrap_or("")),
            (status, code),
            "{label}"
        );
        let (got, body) = status_of(ModelError::from(err.clone())).await;
        // `ModelError` files NotFound and UniqueViolation under its own variants, which
        // answer with the same status; the body code of those two is the model error's.
        assert_eq!(got, status, "ModelError::from({label})");
        assert!(body["error"].is_string(), "{label}");
    }

    // Validation: 422 by default, like every other validation failure; 400 with
    // `errors.validation_response: bad_request`.
    let mut errors = loco_orm::error::ValidationErrors::new();
    errors.add_base("title", "is too short (minimum is 2 characters)");
    let (status, _) = status_of(E::Validation(errors)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn model_error_files_orm_errors_under_its_own_variants() {
    use loco_orm::Error as E;
    assert!(matches!(
        ModelError::from(E::NotFound {
            model: "Note",
            lookup: None,
        }),
        ModelError::EntityNotFound
    ));
    assert!(matches!(
        ModelError::from(E::UniqueViolation(Box::default())),
        ModelError::EntityAlreadyExists
    ));
    let mut errors = loco_orm::error::ValidationErrors::new();
    errors.add_kind(Note::title, loco_orm::error::ErrorKind::Blank);
    match ModelError::from(E::Validation(errors)) {
        ModelError::Validation(v) => {
            assert_eq!(v.errors["title"][0].code, "blank");
            assert_eq!(
                v.errors["title"][0].message.as_deref(),
                Some("can't be blank")
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        ModelError::from(E::Deadlock),
        ModelError::Orm(e) if matches!(*e, E::Deadlock)
    ));
}

#[tokio::test]
async fn ctx_clock_moves_orm_timestamps() {
    on_each_dialect(|test_db| async move {
        let (ctx, _server) = boot(&test_db).await;

        let note = Note::new()
            .set(Note::slug, "clock")
            .set(Note::title, "Clock")
            .create()
            .on(&ctx.db)
            .await
            .unwrap();
        assert_eq!(note.created_at, note.updated_at);

        ctx.clock.travel(chrono::Duration::hours(1));
        let note = note
            .change()
            .set(Note::title, "Later")
            .update()
            .on(&ctx.db)
            .await
            .unwrap();
        // The clock ran on the wall until it travelled, so the gap is the hour plus the
        // few milliseconds between the two writes.
        let gap = note.updated_at - note.created_at;
        assert!(
            gap >= chrono::Duration::hours(1)
                && gap < chrono::Duration::hours(1) + chrono::Duration::seconds(5),
            "{gap}"
        );
        assert_eq!(ctx.db.now(), ctx.clock.now().duration_trunc_micros());

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

trait TruncateMicros {
    fn duration_trunc_micros(self) -> Self;
}
impl TruncateMicros for chrono::DateTime<chrono::Utc> {
    fn duration_trunc_micros(self) -> Self {
        use chrono::DurationRound;
        self.duration_trunc(chrono::Duration::microseconds(1))
            .unwrap()
    }
}

#[tokio::test]
async fn truncate_status_and_reset() {
    on_each_dialect(|test_db| async move {
        let (ctx, _server) = boot(&test_db).await;
        for slug in ["a1", "a2", "a3"] {
            Note::new()
                .set(Note::slug, slug)
                .set(Note::title, "Title")
                .create()
                .on(&ctx.db)
                .await
                .unwrap();
        }
        assert_eq!(db::truncate::<Note>(&ctx.db).await.unwrap(), 3);
        assert_eq!(Note::query().count().on(&ctx.db).await.unwrap(), 0);

        // `RunDbCommand::Truncate` goes through `Hooks::truncate`.
        Note::new()
            .set(Note::slug, "b1")
            .set(Note::title, "Title")
            .create()
            .on(&ctx.db)
            .await
            .unwrap();
        loco_rs::boot::run_db::<SeamApp>(&ctx, loco_rs::boot::RunDbCommand::Truncate)
            .await
            .unwrap();
        assert_eq!(Note::query().count().on(&ctx.db).await.unwrap(), 0);

        // `down` drops the table, `status` says pending, `reset` brings it back.
        db::down::<SeamApp>(&ctx.db, 1).await.unwrap();
        let rows = db::status::<SeamApp>(&ctx.db).await.unwrap();
        assert_eq!(rows[1].state, MigrationState::Pending);
        let table = db::status_table::<SeamApp>(&ctx.db).await.unwrap();
        assert!(table.contains("Create notes"));
        db::reset::<SeamApp>(&ctx.db).await.unwrap();
        assert_eq!(Note::query().count().on(&ctx.db).await.unwrap(), 0);

        // A missing fixture file is an error.
        assert!(db::seed::<Note>(&ctx.db, FsPath::new("no-such-file.yaml"))
            .await
            .is_err());
        let dump = SeamApp::dump(&ctx, FsPath::new("x")).await;
        assert!(dump.is_err());

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// Jobs can be queued before a worker has ever started, on the tables the
/// database commands leave.
#[tokio::test]
async fn db_commands_create_the_queue() {
    use loco_rs::{
        boot::{run_db, RunDbCommand},
        config::{QueueConfig, WorkerMode},
    };

    for command in [
        || RunDbCommand::Migrate,
        || RunDbCommand::Prepare,
        || RunDbCommand::Reset,
    ] {
        on_each_dialect(|test_db| async move {
            let mut config = test_db.config();
            config.database.auto_migrate = false;
            config.workers.mode = WorkerMode::BackgroundQueue;
            let (kind, table) = if config.database.uri.starts_with("sqlite") {
                ("Sqlite", "sqlt_loco_queue")
            } else {
                ("Postgres", "pg_loco_queue")
            };
            let queue: QueueConfig = serde_json::from_value(
                serde_json::json!({ "kind": kind, "uri": config.database.uri }),
            )
            .unwrap();
            config.queue = Some(queue);
            let mut ctx = loco_rs::boot::create_context::<SeamApp>(&Environment::Test, config)
                .await
                .expect("context");

            run_db::<SeamApp>(&ctx, command()).await.unwrap();
            for table in [table.to_string(), format!("{table}_processes")] {
                let (rows,): (i64,) = raw::query(&format!("SELECT COUNT(*) FROM {table}"))
                    .one()
                    .on(&ctx.db)
                    .await
                    .unwrap();
                assert_eq!(rows, 0);
            }
            // The queue's tables are not the app's.
            let schema = db::dump_schema(&ctx.db).await.unwrap().render();
            assert!(!schema.contains("loco_queue"), "{schema}");

            ctx.queue_provider = None;
            ctx.db.close().await;
            test_db.drop_db().await;
        })
        .await;
    }
}

/// Rails' `db:reset` drops, builds and seeds.
#[tokio::test]
async fn db_reset_seeds() {
    use loco_rs::boot::{run_db, RunDbCommand};

    on_each_dialect(|test_db| async move {
        let ctx = loco_rs::boot::create_context::<SeamApp>(&Environment::Test, test_db.config())
            .await
            .expect("context");
        ctx.shared_store.insert(SeedsANote);
        db::migrate::<SeamApp>(&ctx.db).await.unwrap();
        for _ in 0..2 {
            run_db::<SeamApp>(&ctx, RunDbCommand::Reset).await.unwrap();
            let notes = Note::query().all().on(&ctx.db).await.unwrap();
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0].slug, "seeded");
            assert_eq!(notes[0].title, "db/seeds");
        }
    })
    .await;
}

/// A list in a fixture file fills an array column, whatever its elements are.
#[tokio::test]
async fn a_fixture_file_fills_array_columns() {
    let Some(test_db) = TestDb::new(Dialect::Postgres).await else {
        eprintln!("skipping: ORM_PG_URL is not set");
        return;
    };
    let db = Db::connect(&test_db.uri).await.unwrap();
    loco_orm::raw::execute(
        "CREATE TABLE bags (id bigserial PRIMARY KEY, label text, tags text[], sizes bigint[], \
         prices numeric[], flags boolean[], days date[])",
    )
    .run()
    .on(&db)
    .await
    .unwrap();
    let dir = std::env::temp_dir().join(format!("seam_array_fixtures_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("bags.yml"),
        "full: { label: full, tags: [a, b], sizes: [1, 2], prices: [1.5], flags: [true], \
         days: [2024-02-29] }\n\
         empty: { label: empty, tags: [], sizes: [], prices: [], flags: [], days: ~ }\n",
    )
    .unwrap();
    let fixtures = loco_orm::fixtures::FixtureFolder::read(&dir).unwrap();
    let loaded = fixtures.load().on(&db).await;
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(loaded.unwrap(), 2);
    for expected in [
        "label = 'full' AND tags = '{a,b}' AND sizes = '{1,2}' AND prices = '{1.5}' \
         AND flags = '{t}' AND days = '{2024-02-29}'",
        "label = 'empty' AND tags = '{}' AND sizes = '{}' AND prices = '{}' AND flags = '{}' \
         AND days IS NULL",
    ] {
        let found = loco_orm::raw::execute(&format!("DELETE FROM bags WHERE {expected}"))
            .run()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(found, 1, "{expected}");
    }
    db.close().await;
    test_db.drop_db().await;
}

#[tokio::test]
async fn db_prepare_fixtures_load_and_drop() {
    use loco_rs::boot::{run_db, RunDbCommand};

    on_each_dialect(|test_db| async move {
        let mut config = test_db.config();
        config.database.auto_migrate = false;
        let ctx = loco_rs::boot::create_context::<SeamApp>(&Environment::Test, config)
            .await
            .expect("context");

        // A database nothing has run on is migrated (and seeded); a second prepare is a no-op.
        run_db::<SeamApp>(&ctx, RunDbCommand::Prepare)
            .await
            .unwrap();
        assert_eq!(Note::query().count().on(&ctx.db).await.unwrap(), 0);
        run_db::<SeamApp>(&ctx, RunDbCommand::Prepare)
            .await
            .unwrap();
        let rows = db::status::<SeamApp>(&ctx.db).await.unwrap();
        assert!(rows.iter().all(|r| r.state != MigrationState::Pending));

        // No `Hooks::schema`: nothing to load.
        let err = run_db::<SeamApp>(&ctx, RunDbCommand::SchemaLoad)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("no schema to load"), "{err}");

        // `db fixtures load` replaces the rows of every table with a file.
        let dir = std::env::temp_dir().join(format!(
            "seam_fixtures_load_{}_{}",
            std::process::id(),
            test_db.uri.split(':').next().unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("seam_notes.yml"),
            "one: { slug: $LABEL, title: One }\ntwo: { slug: $LABEL, title: Two }\n",
        )
        .unwrap();
        run_db::<SeamApp>(&ctx, RunDbCommand::FixturesLoad(dir.clone()))
            .await
            .unwrap();
        run_db::<SeamApp>(&ctx, RunDbCommand::FixturesLoad(dir.clone()))
            .await
            .unwrap();
        assert_eq!(Note::query().count().on(&ctx.db).await.unwrap(), 2);
        std::fs::remove_dir_all(&dir).unwrap();

        // Dropping is refused in production; otherwise the database goes, and
        // `create_if_missing` brings it back once.
        assert!(db::drop(&test_db.uri, &Environment::Production)
            .await
            .is_err());
        ctx.db.close().await;
        let dropped = db::drop(&test_db.uri, &Environment::Test).await.unwrap();
        assert!(dropped.starts_with("Dropped database"), "{dropped}");
        let created = db::create_if_missing(&test_db.uri).await.unwrap();
        assert!(created.is_some_and(|m| m.starts_with("Created database")));
        assert_eq!(db::create_if_missing(&test_db.uri).await.unwrap(), None);

        test_db.drop_db().await;
    })
    .await;
}

/// Gives the database the tables of `SeamApp` with a note in them, recorded the way Loco 1.x did.
async fn migrated_by_loco_1(db: &Db, second: &str) {
    db::migrate::<SeamApp>(db).await.unwrap();
    for sql in [
        "INSERT INTO seam_notes (slug, title, created_at, updated_at) VALUES \
         ('old', 'Old', '2025-01-02 03:04:05', '2025-01-02 03:04:05')",
        "DROP TABLE schema_migrations",
        "DROP TABLE IF EXISTS ar_internal_metadata",
        "CREATE TABLE seaql_migrations (version varchar NOT NULL PRIMARY KEY, \
         applied_at bigint NOT NULL)",
        "INSERT INTO seaql_migrations VALUES ('m20240101_000001_create_notes', 1700000000)",
        &format!("INSERT INTO seaql_migrations VALUES ('{second}', 1700000001)"),
    ] {
        loco_orm::raw::execute(sql).run().on(db).await.unwrap();
    }
}

/// Every table, and the rows that were there before the upgrade.
async fn tables_and_rows(db: &Db) -> (Vec<String>, String) {
    let master = if db.dialect() == loco_orm::Dialect::Sqlite {
        "SELECT name FROM sqlite_master ORDER BY name"
    } else {
        "SELECT tablename::text FROM pg_tables WHERE schemaname = 'public' ORDER BY tablename"
    };
    let tables: Vec<(String,)> = loco_orm::raw::query(master).all().on(db).await.unwrap();
    let tables = tables.into_iter().map(|(name,)| name).collect();
    let notes = Note::query().order(Note::id).all().on(db).await.unwrap();
    let recorded: Vec<(String, i64)> =
        loco_orm::raw::query("SELECT version, applied_at FROM seaql_migrations ORDER BY 1")
            .all()
            .on(db)
            .await
            .unwrap();
    (tables, format!("{notes:?} {recorded:?}"))
}

#[tokio::test]
async fn a_loco_1_database_is_refused_until_its_records_are_imported() {
    use loco_rs::boot::{create_context, run_db, RunDbCommand};

    on_each_dialect(|test_db| async move {
        let mut config = test_db.config();
        config.database.auto_migrate = false;
        let ctx = create_context::<SeamApp>(&Environment::Test, config.clone())
            .await
            .unwrap();
        migrated_by_loco_1(&ctx.db, "m20240101_000002_create_users").await;
        let before = tables_and_rows(&ctx.db).await;
        let refused = |what: &str, err: &loco_rs::Error| {
            assert!(
                err.to_string().contains("cargo loco db migrations import"),
                "{what}: {err}"
            );
        };

        for command in [
            RunDbCommand::Migrate,
            RunDbCommand::Prepare,
            RunDbCommand::Reset,
            RunDbCommand::Truncate,
            RunDbCommand::FixturesLoad("tests".into()),
        ] {
            let what = format!("{command:?}");
            let err = run_db::<SeamApp>(&ctx, command).await.expect_err(&what);
            refused(&what, &err);
            assert_eq!(tables_and_rows(&ctx.db).await, before, "{what}");
        }

        // The same at boot, whichever switch is on.
        for switch in ["migrate", "truncate", "recreate"] {
            let mut config = config.clone();
            config.database.auto_migrate = switch == "migrate";
            config.database.dangerously_truncate = switch == "truncate";
            config.database.dangerously_recreate = switch == "recreate";
            let booted = SeamApp::boot(StartMode::ServerOnly, &Environment::Test, config).await;
            refused(switch, &booted.err().expect(switch));
            assert_eq!(tables_and_rows(&ctx.db).await, before, "{switch}");
        }

        run_db::<SeamApp>(&ctx, RunDbCommand::MigrationsImport { dry_run: true })
            .await
            .unwrap();
        assert_eq!(tables_and_rows(&ctx.db).await, before);

        for _ in 0..2 {
            run_db::<SeamApp>(&ctx, RunDbCommand::MigrationsImport { dry_run: false })
                .await
                .unwrap();
            let status = db::status::<SeamApp>(&ctx.db).await.unwrap();
            assert!(status.iter().all(|s| s.state == MigrationState::Applied));
        }
        run_db::<SeamApp>(&ctx, RunDbCommand::Migrate)
            .await
            .unwrap();
        assert_eq!(tables_and_rows(&ctx.db).await.1, before.1);

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// A database of Loco 1.x has no mark of its environment until the import leaves one. A test run
/// whose `DATABASE_URL` is production's must not empty it, with the mark or without.
#[tokio::test]
async fn a_test_run_does_not_empty_an_imported_database() {
    use loco_rs::boot::{create_context, run_db, RunDbCommand, StartMode};

    on_each_dialect(|test_db| async move {
        let mut config = test_db.config();
        config.database.auto_migrate = false;
        let owner = Environment::Any("staging".to_string());
        let ctx = create_context::<SeamApp>(&owner, config.clone())
            .await
            .unwrap();
        migrated_by_loco_1(&ctx.db, "m20240101_000002_create_users").await;
        run_db::<SeamApp>(&ctx, RunDbCommand::MigrationsImport { dry_run: false })
            .await
            .unwrap();
        let before = tables_and_rows(&ctx.db).await;

        for (marked, says) in [(true, "`staging`"), (false, "Environment data not found")] {
            if !marked {
                loco_orm::raw::execute("DROP TABLE ar_internal_metadata")
                    .run()
                    .on(&ctx.db)
                    .await
                    .unwrap();
            }
            let before = tables_and_rows(&ctx.db).await;
            for recreate in [false, true] {
                let mut config = config.clone();
                config.database.auto_migrate = true;
                config.database.dangerously_truncate = !recreate;
                config.database.dangerously_recreate = recreate;
                let booted = SeamApp::boot(StartMode::ServerOnly, &Environment::Test, config).await;
                let err = booted.err().expect(says).to_string();
                assert!(err.contains(says), "{err}");
                assert_eq!(tables_and_rows(&ctx.db).await, before, "{says}, {recreate}");
            }
        }
        assert_eq!(tables_and_rows(&ctx.db).await.1, before.1);

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn an_unmatched_loco_1_migration_changes_nothing() {
    use loco_rs::boot::{create_context, run_db, RunDbCommand};

    on_each_dialect(|test_db| async move {
        let mut config = test_db.config();
        config.database.auto_migrate = false;
        let ctx = create_context::<SeamApp>(&Environment::Test, config)
            .await
            .unwrap();
        migrated_by_loco_1(&ctx.db, "m20240101_000002_gone").await;
        let before = tables_and_rows(&ctx.db).await;
        let err = run_db::<SeamApp>(&ctx, RunDbCommand::MigrationsImport { dry_run: false })
            .await
            .unwrap_err();
        assert!(err.to_string().contains("m20240101_000002_gone"), "{err}");
        assert_eq!(tables_and_rows(&ctx.db).await, before);
        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

/// Boots a test app with `mode` and an empty fixture folder.
async fn boot_test_with_mode(
    test_db: &TestDb,
    mode: loco_rs::config::WorkerMode,
) -> loco_rs::testing::prelude::TestApp {
    seam_test::<SeamApp>(test_db, mode).await.expect("boot")
}

/// A test app `H` over `test_db`, not booted yet.
fn seam_test<H: Hooks>(
    test_db: &TestDb,
    mode: loco_rs::config::WorkerMode,
) -> loco_rs::testing::prelude::BootTest<H> {
    let mut config = test_db.config();
    config.workers.mode = mode;
    let dir = std::env::temp_dir().join(format!("seam_no_fixtures_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    loco_rs::testing::prelude::boot_test::<H>()
        .config(config)
        .fixture_path(&dir)
}

#[tokio::test]
async fn boot_test_records_jobs_and_runs_them_inline() {
    use loco_rs::jobs::{Job, Json};

    on_each_dialect(|test_db| async move {
        let app =
            boot_test_with_mode(&test_db, loco_rs::config::WorkerMode::ForegroundBlocking).await;
        app.assert_no_enqueued_jobs();
        MakeNoteJob::perform_later(&app.ctx, &Json("inline".to_string()))
            .await
            .unwrap();
        app.assert_enqueued_jobs(1);
        app.assert_performed_jobs(1);
        app.assert_enqueued_with::<MakeNoteJob>(&Json("inline".to_string()));
        let job = &app.enqueued_jobs_of::<MakeNoteJob>()[0];
        assert_eq!(job.queue, "default");
        assert_eq!(job.args, serde_json::json!("inline"));
        assert_eq!(Note::query().count().on(&app.ctx.db).await.unwrap(), 1);

        // A task runs in the test's database too.
        app.run_task("make_note", &[("slug", "tasked")])
            .await
            .unwrap();
        assert_eq!(Note::query().count().on(&app.ctx.db).await.unwrap(), 2);
        assert!(app.run_task("no_such_task", &[]).await.is_err());
        drop(app);
        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn boot_test_keeps_queued_jobs_until_performed() {
    use loco_rs::jobs::{Job, Json};

    on_each_dialect(|test_db| async move {
        let app = boot_test_with_mode(&test_db, loco_rs::config::WorkerMode::BackgroundQueue).await;
        MakeNoteJob::perform_later(&app.ctx, &Json("later".to_string()))
            .await
            .unwrap();
        app.assert_enqueued_jobs(1);
        app.assert_performed_jobs(0);
        assert_eq!(Note::query().count().on(&app.ctx.db).await.unwrap(), 0);
        assert_eq!(app.perform_enqueued_jobs().await.unwrap(), 1);
        app.assert_performed_jobs(1);
        assert_eq!(Note::query().count().on(&app.ctx.db).await.unwrap(), 1);
        assert_eq!(app.perform_enqueued_jobs().await.unwrap(), 0);

        #[cfg(feature = "mailer")]
        {
            use loco_rs::mailer::{Email, Mailer};

            let email = Email {
                from: Some("seam@example.com".to_string()),
                to: "ann@example.com".to_string(),
                subject: "Hello".to_string(),
                text: "Hi Ann".to_string(),
                ..Email::default()
            };
            SeamMailer::deliver_email(&app.ctx, &email).await.unwrap();
            app.assert_enqueued_emails(1);
            app.assert_no_emails();
            app.perform_enqueued_jobs().await.unwrap();
            app.assert_emails(1);
            assert!(app.deliveries().messages[0].contains("Subject: Hello"));
        }

        app.clear_enqueued_jobs();
        app.assert_no_enqueued_jobs();
        drop(app);
        test_db.drop_db().await;
    })
    .await;
}

/// A yaml fixture keeps its keys and timestamps; a default insert after it does not collide
/// (on PostgreSQL the key sequence moved past the largest seeded key).
#[tokio::test]
async fn seed_with_keys() {
    on_each_dialect(|test_db| async move {
        let (ctx, _server) = boot(&test_db).await;
        let path = std::env::temp_dir().join(format!("seam_notes_{}.yaml", std::process::id()));
        std::fs::write(
            &path,
            "- {id: 7, slug: seven, title: Seven, created_at: \"2023-11-12T12:34:56Z\", updated_at: \"2023-11-12T12:34:56Z\"}\n\
             - {id: 9, slug: nine, title: Nine, created_at: \"2023-11-12T12:34:56Z\", updated_at: \"2023-11-12T12:34:56Z\"}\n",
        )
        .unwrap();
        db::seed::<Note>(&ctx.db, &path).await.unwrap();
        std::fs::remove_file(&path).unwrap();
        let seven = Note::find(7).on(&ctx.db).await.unwrap();
        assert_eq!(seven.slug, "seven");
        assert_eq!(seven.created_at.to_rfc3339(), "2023-11-12T12:34:56+00:00");
        let next = Note::new()
            .set(Note::slug, "ten")
            .set(Note::title, "Ten")
            .create().on(&ctx.db)
            .await
            .unwrap();
        assert!(next.id > Id::new(9));
        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn pragmas_are_applied() {
    let test_db = TestDb::new(Dialect::Sqlite).await.unwrap();
    let mut config = test_db.config().database;
    config
        .sqlite
        .pragmas
        .insert("synchronous".into(), "FULL".into());
    config
        .sqlite
        .pragmas
        .insert("busy_timeout".into(), "1234".into());
    let db = db::connect(&config, &loco_rs::clock::Clock::system())
        .await
        .expect("connect with pragmas");
    // `synchronous = FULL` reads back as 2; the explicit pragma overrides the default.
    let (synchronous,) = loco_orm::raw::query::<(i64,)>("PRAGMA synchronous")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(synchronous, 2);
    let (timeout,) = loco_orm::raw::query::<(i64,)>("PRAGMA busy_timeout")
        .one()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(timeout, 1234);
    db.close().await;
    test_db.drop_db().await;
}

#[test]
fn validation_code_is_the_kind() {
    use loco_orm::error::{ErrorKind, ValidationErrors};
    let mut errors = ValidationErrors::new();
    // A message of the app's own that reads like a default one is still `custom`: the
    // code comes from the kind, never from the text.
    errors.add(Note::title, "can't be blank, says the app");
    errors.add_kind(Note::title, ErrorKind::TooShort { count: 3 });
    errors.add_kind(Note::slug, ErrorKind::Taken);
    let body = loco_rs::validation::ModelValidationErrors::from(errors);
    let codes =
        |field: &str| -> Vec<&str> { body.errors[field].iter().map(|e| e.code.as_str()).collect() };
    assert_eq!(codes("title"), ["custom", "too_short"]);
    assert_eq!(codes("slug"), ["taken"]);
}

#[tokio::test]
async fn converge_follows_the_config_switches() {
    let test_db = TestDb::new(Dialect::Sqlite).await.unwrap();
    // `auto_migrate: false` leaves the schema alone; the test migrates itself.
    let mut config = test_db.config();
    config.database.auto_migrate = false;
    let boot = SeamApp::boot(StartMode::ServerOnly, &Environment::Test, config)
        .await
        .unwrap();
    let ctx = boot.app_context;
    let rows = db::status::<SeamApp>(&ctx.db).await.unwrap();
    assert_eq!(rows[0].state, MigrationState::Pending);
    db::migrate::<SeamApp>(&ctx.db).await.unwrap();
    let rows = db::status::<SeamApp>(&ctx.db).await.unwrap();
    assert_eq!(rows[0].state, MigrationState::Applied);

    // `dangerously_recreate` resets, `dangerously_truncate` empties the tables.
    Note::new()
        .set(Note::slug, "keep")
        .set(Note::title, "Keep")
        .create()
        .on(&ctx.db)
        .await
        .unwrap();
    let mut database = ctx.config.database.clone();
    database.dangerously_truncate = true;
    db::converge::<SeamApp>(&ctx, &database).await.unwrap();
    assert_eq!(Note::query().count().on(&ctx.db).await.unwrap(), 0);

    Note::new()
        .set(Note::slug, "gone")
        .set(Note::title, "Gone")
        .create()
        .on(&ctx.db)
        .await
        .unwrap();
    database.dangerously_truncate = false;
    database.dangerously_recreate = true;
    db::converge::<SeamApp>(&ctx, &database).await.unwrap();
    assert_eq!(Note::query().count().on(&ctx.db).await.unwrap(), 0);

    ctx.db.close().await;
    test_db.drop_db().await;
}

// ---------------------------------------------------------------- serde

#[model(table_name = "seam_serialized")]
#[derive(Serialize, Deserialize)]
pub struct Serialized {
    pub id: Id<Serialized>,
    pub name: String,
}

#[test]
fn a_model_can_derive_serialize() {
    // `#[model]` with `#[derive(Serialize)]` compiles; that is the assertion.
    fn assert_serialize<T: Serialize>() {}
    assert_serialize::<Serialized>();
}

// ---------------------------------------------------------------- pages and auth

#[tokio::test]
async fn an_orm_page_becomes_a_pager() {
    on_each_dialect(|test_db| async move {
        let (ctx, server) = boot(&test_db).await;
        for slug in ["p1", "p2", "p3"] {
            Note::new()
                .set(Note::slug, slug)
                .set(Note::title, "Title")
                .create()
                .on(&ctx.db)
                .await
                .unwrap();
        }
        let body: serde_json::Value = server.get("/notes/page/2").await.json();
        assert_eq!(body["results"].as_array().unwrap().len(), 1);
        assert_eq!(body["pagination"]["page"], 2);
        assert_eq!(body["pagination"]["page_size"], 2);
        assert_eq!(body["pagination"]["total_items"], 3);
        assert_eq!(body["pagination"]["total_pages"], 2);

        ctx.db.close().await;
        test_db.drop_db().await;
    })
    .await;
}

fn bearer(pid: &str) -> String {
    let token = loco_rs::auth::jwt::JWT::new("c2VhbS1zZWNyZXQ=")
        .generate_token(3600, pid.to_string(), serde_json::Map::new())
        .unwrap();
    format!("Bearer {token}")
}

#[tokio::test]
async fn jwt_and_api_key_strategies_run_on_the_orm() {
    on_each_dialect(|test_db| async move {
        let (ctx, server) = boot(&test_db).await;
        SeamUser::new()
            .set(SeamUser::pid, "pid-1")
            .set(SeamUser::api_key, "key-1")
            .create()
            .on(&ctx.db)
            .await
            .unwrap();

        // 200 for a valid user.
        let res = server
            .get("/me")
            .add_header("authorization", bearer("pid-1"))
            .await;
        assert_eq!(res.status_code(), StatusCode::OK);
        assert_eq!(res.json::<serde_json::Value>()["pid"], "pid-1");
        let res = server
            .get("/me")
            .add_header("authorization", "Bearer key-1")
            .await;
        assert_eq!(res.status_code(), StatusCode::OK);
        assert_eq!(res.json::<serde_json::Value>()["pid"], "pid-1");

        // 401 for an unknown user.
        let res = server
            .get("/me")
            .add_header("authorization", bearer("nobody"))
            .await;
        assert_eq!(res.status_code(), StatusCode::UNAUTHORIZED);
        let res = server
            .get("/me")
            .add_header("authorization", "Bearer nope")
            .await;
        assert_eq!(res.status_code(), StatusCode::UNAUTHORIZED);

        // 500 when the database is gone (a closed pool).
        ctx.db.close().await;
        let res = server
            .get("/me")
            .add_header("authorization", bearer("pid-1"))
            .await;
        assert_eq!(res.status_code(), StatusCode::INTERNAL_SERVER_ERROR);
        let res = server
            .get("/me")
            .add_header("authorization", "Bearer key-1")
            .await;
        assert_eq!(res.status_code(), StatusCode::INTERNAL_SERVER_ERROR);

        test_db.drop_db().await;
    })
    .await;
}

// ---------------------------------------------------------------- B7-V prelude

/// `loco_rs::prelude::*` and `loco_orm::prelude::*` side by side: `Hooks` is Loco's, the
/// ORM's lifecycle trait is `Callbacks`, and every name both globs re-export (`Db`, `Id`,
/// `Model`, `Writes`, ...) is the same item, so none is ambiguous (E0659). `Error`,
/// `Result`, `Json` and `Query` are different items on the two sides: `loco_rs::prelude`
/// shadows the ORM's with Loco's, and a file that also globs the ORM's prelude names
/// the one it means.
mod b7v_prelude {
    use loco_orm::prelude::*;
    use loco_rs::app::Hooks;
    #[allow(unused_imports)]
    use loco_rs::prelude::*;

    /// Loco's `Hooks` (the app trait) and the ORM's `Callbacks` (the row lifecycle) both
    /// resolve in one file.
    #[allow(dead_code)]
    fn bounds<H: Hooks, M: Callbacks>() {}

    #[model(table_name = "b7v_things")]
    pub struct Thing {
        pub id: Id<Thing>,
        pub name: String,
    }

    #[allow(dead_code)]
    async fn names_resolve(db: &Db) -> loco_orm::Result<()> {
        let n: i64 = Thing::query().count().on(db).await?;
        let _ = n;
        let _ = Thing::name.eq("x") & Thing::id.gt(Id::new(1));
        Ok(())
    }
}

/// `boot_test`: the test and the handlers its requests reach share one
/// transaction, which no other connection sees and which ends rolled back.
#[tokio::test]
async fn boot_test_runs_each_test_in_a_transaction_rolled_back_at_the_end() {
    use loco_rs::testing::prelude::boot_test;

    on_each_dialect(|test_db| async move {
        let config = test_db.config();
        let app = boot_test::<SeamApp>()
            .config(config.clone())
            .await
            .expect("boot");
        assert!(app.ctx.db.is_pinned());

        let created = app
            .request
            .post("/notes")
            .json(&serde_json::json!({"slug": "pinned", "title": "Pinned"}))
            .await;
        assert_eq!(created.status_code(), StatusCode::CREATED);

        // The handler's write is visible to the test, named or scoped...
        assert_eq!(Note::query().count().on(&app.ctx.db).await.unwrap(), 1);
        let scoped = app.scope(async { Note::query().count().await }).await;
        assert_eq!(scoped.unwrap(), 1);
        // ...and to the next request.
        let counted: serde_json::Value = app.request.get("/notes/count").await.json();
        assert_eq!(counted["count"], 1);

        // Nothing is committed: another connection to the same database sees no row.
        let other = Db::connect(&app.ctx.config.database.uri)
            .await
            .expect("connect");
        assert_eq!(Note::query().count().on(&other).await.unwrap(), 0);
        other.close().await;

        // The next test starts from the same empty tables. The context goes
        // with the app, so its transaction holds no lock the next one waits for.
        let queue = std::sync::Arc::downgrade(app.ctx.queue_provider.as_ref().unwrap());
        drop(app);
        // The test server's own task lets go of its share a moment later.
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            while queue.strong_count() > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the context outlived its test");
        let next = boot_test::<SeamApp>()
            .config(config.clone())
            .await
            .expect("boot");
        assert_eq!(Note::query().count().on(&next.ctx.db).await.unwrap(), 0);
        let same = next
            .request
            .post("/notes")
            .json(&serde_json::json!({"slug": "pinned", "title": "Pinned"}))
            .await;
        assert_eq!(same.status_code(), StatusCode::CREATED);
        drop(next);

        // An isolated test commits, to a database of its own.
        let isolated = boot_test::<SeamApp>()
            .config(config)
            .isolated()
            .await
            .expect("boot");
        assert!(!isolated.ctx.db.is_pinned());
        let uri = isolated.ctx.config.database.uri.clone();
        assert_ne!(uri, test_db.uri);
        let created = isolated
            .request
            .post("/notes")
            .json(&serde_json::json!({"slug": "kept", "title": "Kept"}))
            .await;
        assert_eq!(created.status_code(), StatusCode::CREATED);
        let other = Db::connect(&uri).await.expect("connect");
        assert_eq!(Note::query().count().on(&other).await.unwrap(), 1);
        other.close().await;
        drop(isolated);
        if uri.starts_with("postgres") {
            assert!(
                Db::connect(&uri).await.is_err(),
                "the test database is gone"
            );
        }

        test_db.drop_db().await;
    })
    .await;
}

#[tokio::test]
async fn boot_test_loads_the_fixture_folder_and_finds_rows_by_label() {
    use loco_rs::testing::prelude::boot_test;

    on_each_dialect(|test_db| async move {
        let dir = std::env::temp_dir().join(format!(
            "seam_fixtures_{}_{}",
            std::process::id(),
            test_db.uri.split(':').next().unwrap_or_default()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("seam_notes.yml"),
            "first: { slug: $LABEL, title: First }\nsecond: { slug: $LABEL, title: Second }\n",
        )
        .unwrap();

        let app = boot_test::<SeamApp>()
            .config(test_db.config())
            .fixture_path(&dir)
            .await
            .expect("boot");
        let first: Note = app.fixture("first").await.unwrap();
        assert_eq!(first.slug, "first");
        assert_eq!(first.id, Id::new(loco_orm::fixtures::identify("first")));
        assert!(app.fixture::<Note>("third").await.is_err());

        // A handler sees the fixtures, and a test's changes to them roll back.
        let counted: serde_json::Value = app.request.get("/notes/count").await.json();
        assert_eq!(counted["count"], 2);
        app.scope(async { first.destroy().await }).await.unwrap();
        drop(app);
        let next = boot_test::<SeamApp>()
            .config(test_db.config())
            .fixture_path(&dir)
            .await
            .expect("boot");
        assert!(next.fixture::<Note>("first").await.is_ok());
        drop(next);
        std::fs::remove_dir_all(&dir).ok();
    })
    .await;
}

/// A port of ours, and on Linux the socket that keeps it while the door is closed: it never listens, so a
/// connection is refused, and the kernel gives the port to nobody else.
struct Port(u16, #[allow(dead_code)] Option<tokio::net::TcpSocket>);

impl Port {
    fn held() -> Self {
        let socket = tokio::net::TcpSocket::new_v4().expect("a socket");
        socket.set_reuseaddr(true).expect("an option");
        socket
            .bind("127.0.0.1:0".parse().expect("an address"))
            .expect("bind");
        let port = socket.local_addr().expect("an address").port();
        // Elsewhere a second socket cannot use the port.
        Self(port, cfg!(target_os = "linux").then_some(socket))
    }
}

/// A port that leads to the PostgreSQL server until it is closed: the database, going down.
struct Door {
    port: Port,
    task: tokio::task::JoinHandle<()>,
}

impl Door {
    /// The door of `uri`'s server, and the URI that goes through it.
    async fn open(uri: &str, port: Port) -> (Self, String) {
        let (login, tail) = uri.rsplit_once('@').expect("a login in the URI");
        let (server, database) = tail.split_once('/').expect("a database in the URI");
        let server = if server.contains(':') {
            server.to_owned()
        } else {
            format!("{server}:5432")
        };
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port.0))
            .await
            .expect("bind");
        let task = tokio::spawn(async move {
            // Dropped with the task, which ends every connection.
            let mut open = tokio::task::JoinSet::new();
            while let Ok((mut client, _)) = listener.accept().await {
                let server = server.clone();
                open.spawn(async move {
                    if let Ok(mut server) = tokio::net::TcpStream::connect(server).await {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut server).await;
                    }
                });
            }
        });
        let through = format!("{login}@127.0.0.1:{}/{database}", port.0);
        (Self { port, task }, through)
    }

    async fn close(self) -> Port {
        self.task.abort();
        let _ = self.task.await;
        self.port
    }
}

/// With the database down a request and the readiness check fail at once, not after the five
/// seconds a request may wait for a free connection.
#[tokio::test]
async fn a_database_that_is_down_fails_requests_at_once() {
    let Some(mut test_db) = TestDb::new(Dialect::Postgres).await else {
        eprintln!("skipping: ORM_PG_URL is not set");
        return;
    };
    let direct = test_db.uri.clone();
    let (door, through) = Door::open(&direct, Port::held()).await;
    test_db.uri = through;
    let (ctx, server) = boot(&test_db).await;
    assert_eq!(
        server.get("/_readiness").await.status_code(),
        StatusCode::OK
    );

    let port = door.close().await;
    // The connections that were open are found dead first.
    ctx.db.flush_idle(0).await;
    for (path, status) in [
        ("/notes/count", StatusCode::INTERNAL_SERVER_ERROR),
        ("/_readiness", StatusCode::SERVICE_UNAVAILABLE),
    ] {
        let started = std::time::Instant::now();
        assert_eq!(server.get(path).await.status_code(), status, "{path}");
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_secs(1), "{path}: {took:?}");
    }

    // The app is well again as soon as the database is.
    let (door, _) = Door::open(&direct, port).await;
    assert_eq!(
        server.get("/_readiness").await.status_code(),
        StatusCode::OK
    );
    ctx.db.close().await;
    door.close().await;
    test_db.uri = direct;
    test_db.drop_db().await;
}

/// Starting is different: the app waits for a database that is still coming up.
#[tokio::test]
async fn an_app_starts_before_its_database() {
    let Some(mut test_db) = TestDb::new(Dialect::Postgres).await else {
        eprintln!("skipping: ORM_PG_URL is not set");
        return;
    };
    let direct = test_db.uri.clone();
    let (door, through) = Door::open(&direct, Port::held()).await;
    let port = door.close().await;
    test_db.uri = through;
    let ((ctx, server), (door, _)) = tokio::join!(boot(&test_db), async {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        Door::open(&direct, port).await
    });
    assert_eq!(
        server.get("/_readiness").await.status_code(),
        StatusCode::OK
    );
    ctx.db.close().await;
    door.close().await;
    test_db.uri = direct;
    test_db.drop_db().await;
}
