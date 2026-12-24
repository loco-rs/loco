//! One request, end to end: what the log holds and what a failure answers.

use std::{
    io::Write,
    sync::{Arc, Mutex},
};

use axum::{
    body::Body,
    extract::State,
    http::{Request, StatusCode},
    response::IntoResponse,
    routing::{get, patch},
    Json, Router,
};
use tower::ServiceExt;
use tracing_subscriber::{fmt::MakeWriter, layer::SubscriberExt};

use crate::{
    app::AppContext,
    controller::{route_info::with_route_info, RouteInfo},
    environment::Environment,
    logger::Format,
    orm::prelude::*,
    Result,
};

#[loco_orm::model(table_name = "notes")]
#[derive(serde::Serialize)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub secret_code: String,
}

struct CreateNotes;

impl loco_orm::migrate::Change for CreateNotes {
    fn change(&self, s: &mut loco_orm::migrate::Schema) {
        s.create_table("notes", |t| {
            t.id();
            t.string("title");
            t.string("secret_code");
        });
    }
}

#[derive(Clone, Default)]
struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Buffer {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().expect("lock").clone()).expect("utf8")
    }
}

impl Write for Buffer {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("lock").extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Buffer {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

async fn context(format: Format, environment: Environment) -> AppContext {
    let mut ctx = crate::tests_cfg::app::get_app_context().await;
    ctx.environment = environment.clone();
    ctx.config.logger.enable = true;
    ctx.config.logger.format = format;
    ctx.config.database.query_log_tags = true;
    loco_orm::migrate::Migrator::new(
        &ctx.db,
        loco_orm::migrate::Migrations::new().add(20_240_101_000_002, "create_notes", CreateNotes),
    )
    .up()
    .await
    .expect("migrate");
    loco_orm::raw::execute("INSERT INTO notes (title, secret_code) VALUES ('first', 's3cr3t')")
        .run()
        .on(&ctx.db)
        .await
        .expect("seed");
    super::sql::install(&ctx.db, &ctx.config, &environment);
    ctx
}

async fn update(
    State(_ctx): State<AppContext>,
    Json(body): Json<serde_json::Value>,
) -> Result<String> {
    let note = Note::find(1).await?;
    let title = body["title"].as_str().unwrap_or_default().to_string();
    Note::query()
        .filter(Note::secret_code.eq("s3cr3t"))
        .change()
        .set(Note::title, title)
        .update_all()
        .await?;
    super::job_enqueued(super::describe_job("NotifyJob", &note));
    Ok("ok".to_string())
}

async fn fail() -> Result<String> {
    let note = Note::find(404).await?;
    Ok(note.title)
}

async fn broken() -> Result<String> {
    Err(crate::Error::string("it broke"))
}

async fn panics() -> Result<String> {
    panic!("boom")
}

fn router(ctx: &AppContext) -> Router {
    let route = |method, action| {
        with_route_info(
            super::instrument(method),
            Some(RouteInfo::new("api/notes", action)),
        )
    };
    let router = Router::new()
        .route("/api/notes/{id}", route(patch(update), "update"))
        .route("/api/notes/missing", route(get(fail), "show"))
        .route("/api/broken", route(get(broken), "broken"))
        .route("/api/panic", route(get(panics), "panic"))
        .route("/reset/{reset_token}", route(get(broken), "reset"))
        .layer(tower_http::catch_panic::CatchPanicLayer::custom(|_| {
            crate::Error::InternalServerError.into_response()
        }));
    let router = router.layer(axum::middleware::from_fn(
        crate::controller::middleware::request_id::request_id_middleware,
    ));
    crate::controller::scope_requests(router, ctx).with_state(ctx.clone())
}

/// Serve `request` with the `format` layer capturing the log.
async fn serve(
    ctx: &AppContext,
    format: &Format,
    request: Request<Body>,
) -> (StatusCode, String, String) {
    let buffer = Buffer::default();
    let subscriber = tracing_subscriber::registry()
        .with(crate::logger::init_layer(buffer.clone(), format, false))
        .with(tracing_subscriber::EnvFilter::new(
            "loco_rs=info,loco_orm=info",
        ));
    let guard = tracing::subscriber::set_default(subscriber);
    let response = router(ctx).oneshot(request).await.expect("response");
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    drop(guard);
    (
        status,
        String::from_utf8_lossy(&body).into_owned(),
        buffer.text(),
    )
}

fn patch_request() -> Request<Body> {
    let body = r#"{"title":"new","password":"hunter2"}"#;
    Request::patch("/api/notes/1?token=abc")
        .header("content-type", "application/json")
        .header("content-length", body.len().to_string())
        .header("x-request-id", "4f1c")
        .body(Body::from(body))
        .expect("request")
}

#[tokio::test]
async fn a_request_logs_one_rails_block() {
    let ctx = context(Format::Rails, Environment::Test).await;
    let (status, _, log) = serve(&ctx, &Format::Rails, patch_request()).await;
    assert_eq!(status, StatusCode::OK, "{log}");
    assert_eq!(log.matches("Started ").count(), 1, "{log}");
    for expected in [
        "Started PATCH /api/notes/1?token=[FILTERED]",
        " [req 4f1c]",
        "Processing by api/notes#update as JSON params=",
        r#""password":"[FILTERED]""#,
        r#""title":"new""#,
        "Note Load (",
        "/*action:update,controller:api/notes,request_id:4f1c*/",
        "src/instrumentation/tests.rs:",
        "Enqueued NotifyJob (note 1)",
        "Completed 200 OK in ",
        "2 queries | Jobs: 1)",
    ] {
        assert!(log.contains(expected), "missing {expected}:\n{log}");
    }
    assert!(!log.contains("hunter2"), "{log}");
    assert!(!log.contains("s3cr3t"), "{log}");
}

#[tokio::test]
async fn json_format_writes_one_object_per_request() {
    let ctx = context(Format::Json, Environment::Test).await;
    let (_, _, log) = serve(&ctx, &Format::Json, patch_request()).await;
    assert_eq!(log.lines().count(), 1, "{log}");
    let record: serde_json::Value = serde_json::from_str(log.trim()).expect("one object");
    assert_eq!(record["event"], "request");
    assert_eq!(record["controller"], "api/notes");
    assert_eq!(record["status"], 200);
    assert_eq!(record["queries"], 2);
    assert_eq!(record["sql"][0]["name"], "Note Load");
}

#[tokio::test]
async fn compact_format_is_unchanged() {
    let ctx = context(Format::Compact, Environment::Test).await;
    let (status, _, log) = serve(&ctx, &Format::Compact, patch_request()).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!log.contains("Started "), "{log}");
    assert!(!log.contains("Note Load"), "{log}");
}

#[tokio::test]
async fn development_answers_a_server_error_with_the_line_and_sql() {
    let ctx = context(Format::Rails, Environment::Development).await;
    let request = Request::get("/api/broken")
        .header("accept", "text/html")
        .body(Body::empty())
        .expect("request");
    let (status, page, log) = serve(&ctx, &Format::Rails, request).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(page.contains("it broke"), "{page}");
    assert!(
        page.contains("Source: src/instrumentation/tests.rs:"),
        "{page}"
    );
    assert!(page.contains("Err(crate::Error::string("), "{page}");
    assert!(log.contains("Error: it broke"), "{log}");

    let request = Request::get("/api/broken")
        .header("accept", "application/json")
        .body(Body::empty())
        .expect("request");
    let (_, body, _) = serve(&ctx, &Format::Rails, request).await;
    let body: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(body["error"], "internal_server_error");
    assert_eq!(body["debug"]["exception"], "it broke");
    assert!(body["debug"]["source"]
        .as_str()
        .is_some_and(|s| s.starts_with("src/instrumentation/tests.rs:")));
}

#[tokio::test]
async fn production_keeps_the_plain_error_body() {
    let ctx = context(Format::Json, Environment::Production).await;
    let request = Request::get("/api/broken")
        .body(Body::empty())
        .expect("request");
    let (_, body, _) = serve(&ctx, &Format::Json, request).await;
    assert!(!body.contains("debug"), "{body}");
    assert!(!body.contains("it broke"), "{body}");
}

#[tokio::test]
async fn reports_go_to_the_named_sinks() {
    use crate::error_reporter::{ErrorReport, ErrorReporter, ErrorSink};

    #[derive(Clone, Default)]
    struct Seen(Arc<Mutex<Vec<ErrorReport>>>);
    impl ErrorSink for Seen {
        fn name(&self) -> &'static str {
            "seen"
        }
        fn report(&self, report: &ErrorReport) {
            self.0.lock().expect("lock").push(report.clone());
        }
    }

    let mut ctx = context(Format::Rails, Environment::Test).await;
    ctx.errors = ErrorReporter::new(vec!["seen".to_string()]);
    let seen = Seen::default();
    ctx.errors.register(seen.clone());

    ctx.errors.report(
        &crate::Error::string("charge failed"),
        crate::context!(post_id = 7, api_token = "abc"),
    );
    let request = Request::get("/api/broken")
        .body(Body::empty())
        .expect("request");
    serve(&ctx, &Format::Rails, request).await;

    let reports = seen.0.lock().expect("lock");
    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0].message, "charge failed");
    assert_eq!(reports[0].context["post_id"], 7);
    assert_eq!(reports[0].context["api_token"], "[FILTERED]");
    assert!(reports[0].handled);
    assert!(!reports[1].handled);
    assert_eq!(reports[1].context["action"], "broken");
}

#[tokio::test]
async fn a_panic_keeps_its_message_and_line() {
    let ctx = context(Format::Rails, Environment::Development).await;
    let request = Request::get("/api/panic")
        .body(Body::empty())
        .expect("request");
    let (status, body, _) = serve(&ctx, &Format::Rails, request).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let body: serde_json::Value = serde_json::from_str(&body).expect("json");
    assert_eq!(body["debug"]["exception"], "panic: boom");
    assert!(body["debug"]["source"]
        .as_str()
        .is_some_and(|s| s.starts_with("src/instrumentation/tests.rs:")));
}

#[tokio::test]
async fn secrets_in_the_path_are_masked() {
    let ctx = context(Format::Rails, Environment::Test).await;
    let request = Request::get("/reset/abc123")
        .body(Body::empty())
        .expect("request");
    let (_, _, log) = serve(&ctx, &Format::Rails, request).await;
    assert!(log.contains("Started GET /reset/[FILTERED]"), "{log}");
    assert!(!log.contains("abc123"), "{log}");

    let request = Request::get("/reset/ab%2Bc%3D")
        .body(Body::empty())
        .expect("request");
    let (_, _, log) = serve(&ctx, &Format::Rails, request).await;
    assert!(log.contains("Started GET /reset/[FILTERED]"), "{log}");
    assert!(!log.contains("ab%2Bc"), "{log}");
}

struct NotifyJob;

impl crate::jobs::Job for NotifyJob {
    type Args = Note;

    async fn perform(_ctx: &AppContext, _note: Note) -> Result<()> {
        Ok(())
    }
}

async fn notify(State(ctx): State<AppContext>) -> Result<String> {
    let note = Note::find(1).await?;
    <NotifyJob as crate::jobs::Job>::perform_later(&ctx, &note).await?;
    Ok("ok".to_string())
}

#[tokio::test]
async fn a_drawn_route_names_its_action_and_the_jobs_it_queued() {
    let ctx = context(Format::Rails, Environment::Test).await;
    let mut set = crate::controller::RouteSet::new();
    set.get("/drawn", notify);
    let router = set.into_router(&ctx).expect("routes");
    let router = crate::controller::scope_requests(router, &ctx).with_state(ctx.clone());

    let buffer = Buffer::default();
    let subscriber = tracing_subscriber::registry()
        .with(crate::logger::init_layer(
            buffer.clone(),
            &Format::Rails,
            false,
        ))
        .with(tracing_subscriber::EnvFilter::new(
            "loco_rs=info,loco_orm=info",
        ));
    let guard = tracing::subscriber::set_default(subscriber);
    let request = Request::get("/drawn").body(Body::empty()).expect("request");
    let response = router.oneshot(request).await.expect("response");
    drop(guard);

    let log = buffer.text();
    assert_eq!(response.status(), StatusCode::OK, "{log}");
    for expected in [
        "Processing by ",
        "#notify",
        "Enqueued NotifyJob (note 1)",
        "Jobs: 1",
    ] {
        assert!(log.contains(expected), "missing {expected}:\n{log}");
    }
}

struct ReadNotesJob;

impl crate::jobs::Job for ReadNotesJob {
    type Args = Note;

    async fn perform(_ctx: &AppContext, note: Note) -> Result<()> {
        Note::find(note.id).await?;
        tracing::info!("read the note");
        Ok(())
    }
}

#[tokio::test]
async fn a_jobs_lines_and_statements_name_the_request_that_queued_it() {
    let mut ctx = context(Format::Rails, Environment::Test).await;
    ctx.config.workers.mode = crate::config::WorkerMode::ForegroundBlocking;
    let note = Note::find(1).on(&ctx.db).await.expect("the note");
    let buffer = Buffer::default();
    let subscriber = tracing_subscriber::registry()
        .with(crate::logger::init_layer(
            buffer.clone(),
            &Format::Compact,
            false,
        ))
        // What a level of debug sets with the spans for an exporter off.
        .with(tracing_subscriber::EnvFilter::new(
            "loco_rs=debug,loco_rs::span=off",
        ));
    let guard = tracing::subscriber::set_default(subscriber);
    let queued = async { <ReadNotesJob as crate::jobs::Job>::perform_later(&ctx, &note).await };
    crate::bgworker::execution::queued_by(Some("4f1c".into()), queued)
        .await
        .expect("the job runs");
    drop(guard);

    let log = buffer.text();
    let line = |text: &str| {
        let mut lines = log.lines().filter(|line| line.contains(text));
        lines
            .next_back()
            .unwrap_or_else(|| panic!("no {text}:\n{log}"))
    };
    let own = line("read the note");
    assert!(own.contains("job=\"ReadNotesJob\""), "{own}");
    assert!(own.contains("job_id="), "{own}");
    assert!(own.contains("request_id=\"4f1c\""), "{own}");

    let loads: Vec<&str> = log.lines().filter(|l| l.contains("Note Load (")).collect();
    assert_eq!(loads.len(), 2, "its argument and its own:\n{log}");
    for load in &loads {
        assert!(
            load.contains("/*job:ReadNotesJob,request_id:4f1c*/"),
            "{load}"
        );
    }
    // Loco finds the argument: no line of the app does.
    assert!(!loads[0].contains(".rs:"), "{}", loads[0]);
    assert!(
        loads[1].contains("src/instrumentation/tests.rs:"),
        "{}",
        loads[1]
    );
}
