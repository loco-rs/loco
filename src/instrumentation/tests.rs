//! One request, end to end: what the log holds and what a failure answers.

use std::{
    io::Write,
    sync::{Arc, Mutex},
};

use axum::{
    body::Body,
    extract::State,
    http::{HeaderMap, Request, StatusCode},
    response::IntoResponse as _,
    routing::{get, patch},
    Json, Router,
};
use tower::ServiceExt;
use tracing_subscriber::{fmt::MakeWriter, layer::SubscriberExt};

use crate::{
    app::AppContext,
    controller::{
        middleware::{catch_panic::CatchPanic, logger, MiddlewareLayer as _},
        RouteInfo,
    },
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
    // Its warning comes once in a process: here, not in a test's log.
    crate::db::signing_secret(&ctx.config, &environment);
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
    super::job_enqueued(super::describe_job(
        "NotifyJob",
        &crate::jobs::JobArgs::serialize_args(&note)?,
    ));
    Ok("ok".to_string())
}

async fn queue_many() -> Result<String> {
    for id in 0..1000 {
        super::job_enqueued(super::describe_job("NotifyJob", &id.into()));
    }
    Ok("ok".to_string())
}

async fn fail() -> Result<String> {
    let note = Note::find(404).await?;
    Ok(note.title)
}

async fn broken() -> Result<String> {
    Err(crate::Error::string("it broke"))
}

#[derive(serde::Deserialize)]
struct Titled {
    title: String,
}

async fn typed(crate::controller::Json(body): crate::controller::Json<Titled>) -> Result<String> {
    Ok(body.title)
}

/// A secret column with a rule, so that a refused one is in the error.
#[loco_orm::model(table_name = "notes")]
pub struct ShortNote {
    pub id: i64,
    #[validate(length(maximum = 5))]
    pub title: String,
    #[validate(length(maximum = 5))]
    pub secret_code: String,
}

async fn invalid(Json(body): Json<serde_json::Value>) -> Result<String> {
    let text = |name: &str| body[name].as_str().unwrap_or_default().to_string();
    ShortNote::create(NewShortNote {
        title: text("title"),
        secret_code: text("secret_code"),
    })
    .await?;
    Ok(String::new())
}

async fn bad_sql() -> Result<String> {
    loco_orm::raw::execute("UPDATE notes SET nowhere = 'pr1vate' WHERE id = ?")
        .bind(77_001_i64)
        .run()
        .await?;
    Ok(String::new())
}

async fn refused() -> Result<String> {
    Err(crate::Error::Unauthorized("no key was sent".to_string()))
}

#[derive(Debug, thiserror::Error)]
#[error("it is held")]
struct Held;

#[derive(Debug, thiserror::Error)]
#[error("taken")]
struct Taken(#[source] Held);

impl crate::errors::HttpError for Taken {
    fn status(&self) -> StatusCode {
        StatusCode::CONFLICT
    }
}

async fn wrapped() -> Result<String> {
    Err(crate::Error::Http(Box::new(Taken(Held))))
}

async fn panics() -> Result<String> {
    panic!("boom")
}

fn router(ctx: &AppContext) -> Router {
    let route =
        |method, action| super::instrument(method, Some(RouteInfo::new("api/notes", action)), None);
    let router = Router::new()
        .route("/api/notes/{id}", route(patch(update), "update"))
        .route("/api/notes/notify", route(get(queue_many), "notify"))
        .route("/api/notes/missing", route(get(fail), "show"))
        .route("/api/broken", route(get(broken), "broken"))
        .route("/api/typed", route(axum::routing::post(typed), "typed"))
        .route("/api/refused", route(get(refused), "refused"))
        .route("/api/wrapped", route(get(wrapped), "wrapped"))
        .route("/api/panic", route(get(panics), "panic"))
        .route("/reset/{reset_token}", route(get(broken), "reset"))
        .route(
            "/api/invalid",
            route(axum::routing::post(invalid), "invalid"),
        )
        .route("/api/sql", route(get(bad_sql), "sql"));
    let router = CatchPanic { enable: true }.apply(router).expect("layer");
    let traced = logger::new(&logger::Config { enable: true }, &ctx.environment);
    let router = traced.apply(router).expect("layer");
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
    serve_filtered(ctx, format, "loco_rs=info,loco_orm=info", request).await
}

async fn serve_filtered(
    ctx: &AppContext,
    format: &Format,
    filter: &str,
    request: Request<Body>,
) -> (StatusCode, String, String) {
    let buffer = Buffer::default();
    let subscriber = tracing_subscriber::registry()
        .with(crate::logger::init_layer(buffer.clone(), format, false))
        .with(tracing_subscriber::EnvFilter::new(filter));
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
        "/*action:update,controller:api/notes*/",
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

/// What production writes: the count and time of the statements, their text
/// only at debug level.
#[tokio::test]
async fn production_leaves_the_text_of_statements_to_the_debug_level() {
    use crate::logger::LogLevel;
    for (level, with_text) in [(LogLevel::Info, false), (LogLevel::Debug, true)] {
        let mut ctx = context(Format::Json, Environment::Production).await;
        ctx.config.logger.level = level;
        let (_, _, log) = serve(&ctx, &Format::Json, patch_request()).await;
        assert_eq!(log.lines().count(), 1, "{log}");
        let record: serde_json::Value = serde_json::from_str(log.trim()).expect("one object");
        assert_eq!(record["queries"], 2);
        assert!(record["db_ms"].as_f64().is_some_and(|ms| ms > 0.0), "{log}");
        assert_eq!(record["params"]["title"], "new");
        assert_eq!(record["jobs"][0], "NotifyJob (note 1)");
        assert_eq!(record.get("sql").is_some(), with_text, "{log}");
        assert_eq!(log.contains("SELECT"), with_text, "{log}");

        let (_, _, log) = serve(&ctx, &Format::Rails, patch_request()).await;
        assert!(log.contains(", 2 queries | Jobs: 1)"), "{log}");
        assert_eq!(log.contains("Note Load ("), with_text, "{log}");
        assert!(!log.contains("more statements"), "{log}");
    }
}

#[tokio::test]
async fn a_request_that_queues_many_jobs_names_the_first_and_counts_the_rest() {
    let ctx = context(Format::Json, Environment::Test).await;
    let request = || {
        axum::http::Request::get("/api/notes/notify")
            .body(axum::body::Body::empty())
            .unwrap()
    };
    let (_, _, log) = serve(&ctx, &Format::Json, request()).await;
    let record: serde_json::Value = serde_json::from_str(&log).expect("one object");
    let jobs = record["jobs"].as_array().expect("jobs");
    assert_eq!(jobs.len(), 200);
    assert_eq!(jobs[199], "NotifyJob (199)");
    assert_eq!(record["jobs_left_out"], 800);

    let (_, _, log) = serve(&ctx, &Format::Rails, request()).await;
    assert_eq!(log.matches("Enqueued NotifyJob").count(), 200, "{log}");
    assert!(log.contains("  .. 800 more jobs\n"), "{log}");
    assert!(log.contains(" | Jobs: 1000)"), "{log}");

    let (_, _, log) = serve(&ctx, &Format::Json, patch_request()).await;
    assert!(!log.contains("jobs_left_out"), "{log}");
}

/// Only Loco's own event is written as it is: an app's event with the same
/// target is searched like any line.
#[tokio::test]
async fn an_event_that_only_looks_like_the_record_is_filtered() {
    let buffer = Buffer::default();
    let guard = tracing::subscriber::set_default(tracing_subscriber::registry().with(
        crate::logger::init_layer(buffer.clone(), &Format::Json, false),
    ));
    let record = r#"{"password":"hunter2"}"#;
    tracing::info!(target: "loco_rs::request", record);
    drop(guard);
    assert_eq!(buffer.text().trim(), r#"{"password":"[FILTERED]"}"#);
}

/// A layer that asks which request a line belongs to, as an exporter does.
struct Asks(Arc<Mutex<Vec<serde_json::Value>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Asks {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        if event.metadata().target() == "loco_rs::request" {
            let context = super::request_context().expect("a request");
            self.0.lock().expect("lock").push(context.into());
        }
    }
}

#[tokio::test]
async fn a_layer_can_read_the_request_while_its_line_is_written() {
    let ctx = context(Format::Json, Environment::Test).await;
    let seen = Arc::new(Mutex::new(Vec::new()));
    let guard =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(Asks(seen.clone())));
    let response = router(&ctx).oneshot(patch_request()).await;
    axum::body::to_bytes(response.expect("response").into_body(), usize::MAX)
        .await
        .expect("body");
    drop(guard);
    let seen = seen.lock().expect("lock");
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0]["request_id"], "4f1c");
    assert_eq!(seen[0]["controller"], "api/notes");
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
async fn development_says_why_a_body_was_refused() {
    for (environment, shown) in [
        (Environment::Development, true),
        (Environment::Production, false),
    ] {
        let ctx = context(Format::Json, environment).await;
        let request = Request::post("/api/typed")
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .expect("request");
        let (status, body, _) = serve(&ctx, &Format::Json, request).await;
        assert!(status.is_client_error(), "{status}");
        let body: serde_json::Value = serde_json::from_str(&body).expect("json");
        assert_eq!(body["error"], "unprocessable_entity");
        let reason = body["debug"]["exception"].as_str().unwrap_or_default();
        assert_eq!(reason.contains("missing field `title`"), shown, "{body}");
        // An answer the handler chose is not an exception.
        let request = Request::get("/api/nowhere")
            .body(Body::empty())
            .expect("request");
        let (_, body, _) = serve(&ctx, &Format::Json, request).await;
        assert!(!body.contains("debug"), "{body}");
    }
}

/// Whichever extractor refuses a request, the answer has the shape and the name
/// of its status, and nothing that was sent.
#[tokio::test]
async fn a_refused_request_is_answered_in_the_shape_of_an_error() {
    use crate::controller::{extractor::valid::Valid, views::pagination::PaginationQuery};
    use axum::{
        extract::{Form, Multipart, Path, Query},
        routing::post,
    };

    #[derive(Debug, serde::Deserialize)]
    enum Order {
        Newest,
    }
    #[derive(Debug, serde::Deserialize, validator::Validate)]
    struct Sorted {
        #[allow(dead_code)]
        order: Order,
    }

    const SENT: &str = "zqxsent";
    let ctx = context(Format::Json, Environment::Production).await;
    let route = |method| super::instrument(method, Some(RouteInfo::new("some", "some")), None);
    let router = Router::new()
        .route(
            "/loco",
            route(post(|_: crate::controller::Json<Titled>| async {})),
        )
        .route("/axum", route(post(|_: Json<Titled>| async {})))
        .route("/form", route(post(|_: Form<Titled>| async {})))
        .route("/form", route(get(|_: Form<Titled>| async {})))
        .route("/multipart", route(post(|_: Multipart| async {})))
        .route("/text", route(post(|_: String| async {})))
        .route("/page", route(get(|_: Query<PaginationQuery>| async {})))
        .route("/valid", route(get(|_: Valid<Query<Sorted>>| async {})))
        .route("/id/{id}", route(get(|_: Path<i64>| async {})))
        .route(
            "/own",
            route(get(|| async {
                (StatusCode::BAD_REQUEST, "Failed, says the app")
            })),
        );
    let router = crate::controller::scope_requests(router, &ctx).with_state(ctx.clone());
    let answer = async |method: &str, path: &str, kind: &str, body: Vec<u8>| {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("content-type", kind)
            .body(Body::from(body))
            .expect("request");
        let response = router.clone().oneshot(request).await.expect("response");
        let status = response.status().as_u16();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        (status, String::from_utf8_lossy(&body).into_owned())
    };

    let json = "application/json";
    let form = "application/x-www-form-urlencoded";
    let deep = format!(
        r#"{{"title":{}"{SENT}"{}}}"#,
        "[".repeat(200),
        "]".repeat(200)
    );
    let wrong = format!(r#"{{"title":{{"{SENT}":1}}}}"#);
    let cases: Vec<(u16, &str, String, &str, Vec<u8>)> = vec![
        (400, "GET", format!("/page?page_size={SENT}"), "", vec![]),
        (400, "GET", format!("/valid?order={SENT}"), "", vec![]),
        (400, "GET", format!("/id/{SENT}"), "", vec![]),
        (400, "GET", format!("/form?other={SENT}"), "", vec![]),
        (400, "POST", "/loco".into(), json, SENT.into()),
        (400, "POST", "/axum".into(), json, SENT.into()),
        (400, "POST", "/multipart".into(), json, SENT.into()),
        (400, "POST", "/text".into(), "text/plain", vec![0xff]),
        (413, "POST", "/loco".into(), json, vec![b' '; 3_000_000]),
        (413, "POST", "/axum".into(), json, vec![b' '; 3_000_000]),
        (413, "POST", "/form".into(), form, vec![b'a'; 3_000_000]),
        (
            413,
            "POST",
            "/text".into(),
            "text/plain",
            vec![b'a'; 3_000_000],
        ),
        (415, "POST", "/loco".into(), "text/zqxsent", vec![]),
        (415, "POST", "/axum".into(), "text/zqxsent", vec![]),
        (415, "POST", "/form".into(), "text/zqxsent", vec![]),
        (422, "POST", "/loco".into(), json, wrong.clone().into()),
        (422, "POST", "/axum".into(), json, wrong.into()),
        (422, "POST", "/loco".into(), json, deep.into()),
        (422, "POST", "/form".into(), form, SENT.into()),
    ];
    for (status, method, path, kind, body) in cases {
        let (answered, text) = answer(method, &path, kind, body).await;
        assert_eq!(answered, status, "{path} {text}");
        let shown: serde_json::Value = serde_json::from_str(&text).expect(&text);
        let name = match status {
            400 => "Bad Request",
            status => crate::errors::canonical_code(StatusCode::from_u16(status).unwrap()),
        };
        assert_eq!(shown["error"], name, "{path} {text}");
        assert!(!text.contains(SENT), "{path} {text}");
        let described = status != 400
            || path.contains('?') && !path.starts_with("/form")
            || path.contains("/id/");
        assert_eq!(shown["description"].is_string(), described, "{path} {text}");
    }
    let own = answer("GET", "/own", "", vec![]).await;
    assert_eq!(own, (400, "Failed, says the app".to_string()));
}

fn get_request(path: &str) -> Request<Body> {
    Request::get(path).body(Body::empty()).expect("request")
}

fn untitled() -> Request<Body> {
    Request::post("/api/typed")
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .expect("request")
}

#[tokio::test]
async fn the_line_of_a_refused_request_says_why_and_no_other_event_does() {
    for (environment, whole) in [(Environment::Production, false), (Environment::Test, true)] {
        let ctx = context(Format::Json, environment).await;
        for (request, status, message, details) in [
            (untitled(), 422, "missing field `title`", "JsonDataError"),
            (
                get_request("/api/notes/missing"),
                404,
                "Couldn't find Note with 'id'=404",
                "NotFound {",
            ),
            (
                get_request("/api/refused"),
                401,
                "no key was sent",
                "Unauthorized(",
            ),
            (get_request("/api/wrapped"), 409, "taken", "Taken("),
        ] {
            let (answered, _, log) = serve(&ctx, &Format::Json, request).await;
            assert_eq!(answered, status);
            assert_eq!(log.lines().count(), 1, "{log}");
            let record: serde_json::Value = serde_json::from_str(log.trim()).expect("one object");
            assert_eq!(record["level"], "INFO");
            assert_eq!(record["status"], status);
            let said = |field: &str| record[field].as_str().unwrap_or_default().to_string();
            assert!(said("error").contains(message), "{log}");
            assert_eq!(said("error_details").contains(details), whole, "{log}");
            assert_eq!(said("error_causes") == "it is held", whole && status == 409);
            if !whole {
                for field in ["error_details", "error_causes", "error_source"] {
                    assert!(record.get(field).is_none(), "{log}");
                }
            }
        }
    }
    let ctx = context(Format::Rails, Environment::Development).await;
    let (_, _, log) = serve(&ctx, &Format::Rails, get_request("/api/wrapped")).await;
    assert!(!log.contains("controller_error"), "{log}");
    assert!(log.contains("  Error: taken"), "{log}");
    assert!(log.contains("\n  Caused by: it is held\n"), "{log}");
    assert!(log.contains("\n  Details: Taken("), "{log}");
}

#[tokio::test]
async fn a_refused_value_is_nowhere_in_the_line_but_in_the_parameters() {
    let ctx = context(Format::Json, Environment::Production).await;
    let request = Request::post("/api/invalid")
        .header("content-type", "application/json")
        .body(Body::from(
            r#"{"title":"much too long","secret_code":"s3cret-value"}"#,
        ))
        .expect("request");
    let (status, _, log) = serve(&ctx, &Format::Json, request).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let mut record: serde_json::Value = serde_json::from_str(log.trim()).expect("one object");
    assert!(!log.contains("s3cret-value"), "{log}");
    let params = record["params"].take();
    assert_eq!(params["title"], "much too long");
    assert_eq!(params["secret_code"], "[FILTERED]");
    assert!(!record.to_string().contains("much too long"), "{log}");
    assert!(
        record["error"]
            .as_str()
            .is_some_and(|error| error.contains("Title is too long")),
        "{log}"
    );
}

const EVERYTHING: &str = "loco_rs=info,loco_orm=info,tower_http=info";

#[tokio::test]
async fn a_server_error_is_told_by_its_line_alone() {
    let ctx = context(Format::Json, Environment::Production).await;
    for (path, field, text) in [
        ("/api/broken", "error", "it broke"),
        ("/api/broken", "error_details", "Message("),
        (
            "/api/broken",
            "error_source",
            "src/instrumentation/tests.rs:",
        ),
        ("/api/sql", "error", "nowhere"),
        ("/api/sql", "error_sql", "UPDATE notes SET nowhere = "),
    ] {
        let (status, _, log) =
            serve_filtered(&ctx, &Format::Json, EVERYTHING, get_request(path)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(log.lines().count(), 1, "{log}");
        let record: serde_json::Value = serde_json::from_str(log.trim()).expect("one object");
        assert_eq!(record["event"], "request");
        assert_eq!(record["level"], "ERROR");
        let said = record[field].as_str().unwrap_or_default();
        assert!(said.contains(text), "{field}: {log}");
        assert!(!log.contains("connection_pool"), "{log}");
        assert!(!log.contains("77001"), "{log}");
    }
    let (_, _, log) =
        serve_filtered(&ctx, &Format::Json, EVERYTHING, get_request("/api/panic")).await;
    assert_eq!(log.lines().count(), 1, "{log}");
    assert_eq!(log.matches("panic: boom").count(), 1, "{log}");
    let ctx = context(Format::Rails, Environment::Production).await;
    let (_, _, log) =
        serve_filtered(&ctx, &Format::Rails, EVERYTHING, get_request("/api/sql")).await;
    assert!(log.contains("\n  Statement: UPDATE notes"), "{log}");
    assert_eq!(log.matches("Completed 500").count(), 1, "{log}");
    assert!(!log.contains("controller_error"), "{log}");
}

/// Where a log has no such line, each part keeps its event.
#[tokio::test]
async fn a_server_error_is_an_event_where_no_line_tells_of_it() {
    let ctx = context(Format::Compact, Environment::Production).await;
    for (path, events) in [
        ("/api/broken", &["controller_error", "response failed"][..]),
        (
            "/api/panic",
            &["server_panic", "controller_error", "response failed"][..],
        ),
    ] {
        let (_, _, log) =
            serve_filtered(&ctx, &Format::Compact, EVERYTHING, get_request(path)).await;
        for event in events {
            assert_eq!(log.matches(event).count(), 1, "{log}");
        }
    }
}

/// Without a line in every log, an error the client made is an event too.
#[tokio::test]
async fn a_refusal_is_an_event_where_no_line_tells_of_it() {
    let compact = context(Format::Compact, Environment::Production).await;
    let json = context(Format::Json, Environment::Production).await;
    let mut file = context(Format::Json, Environment::Production).await;
    file.config.logger.file_appender = Some(
        serde_json::from_value(serde_json::json!({
            "enable": true, "non_blocking": false, "level": "info", "format": "compact",
            "rotation": "never", "max_log_files": 1,
        }))
        .expect("file appender"),
    );
    for (ctx, format, filter) in [
        (&compact, Format::Compact, "loco_rs=info"),
        (&json, Format::Json, "loco_rs=warn"),
        (&file, Format::Json, "loco_rs=info"),
    ] {
        let (status, _, log) = serve_filtered(ctx, &format, filter, untitled()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(log.matches("controller_error").count(), 1, "{log}");
        assert!(log.contains("missing field `title`"), "{log}");
    }
    // Outside a request there is no line at all.
    let buffer = Buffer::default();
    let guard = tracing::subscriber::set_default(tracing_subscriber::registry().with(
        crate::logger::init_layer(buffer.clone(), &Format::Json, false),
    ));
    let _ = crate::Error::Unauthorized("no key was sent".into()).into_response();
    drop(guard);
    assert!(buffer.text().contains("controller_error"));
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
    serve(&ctx, &Format::Rails, get_request("/api/broken")).await;
    // Also when nothing is logged.
    ctx.config.logger.enable = false;
    serve_filtered(&ctx, &Format::Rails, "off", get_request("/api/broken")).await;

    let reports = seen.0.lock().expect("lock");
    assert_eq!(reports.len(), 3);
    assert_eq!(reports[2].message, "it broke");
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

/// `?return_to=` carries the address a visitor asked for, parameters included.
#[tokio::test]
async fn secrets_of_an_address_in_a_parameter_are_masked() {
    for format in [Format::Rails, Format::Json] {
        let ctx = context(format.clone(), Environment::Test).await;
        let body = r#"{"title":"new","return_to":"/notes?token=s3cr3t-b&page=3"}"#;
        let request =
            Request::patch("/api/notes/1?return_to=%2Fnotes%3Ftoken%3Ds3cr3t-q%26page%3D2")
                .header("content-type", "application/json")
                .header("content-length", body.len().to_string())
                .body(Body::from(body))
                .expect("request");
        let (_, _, log) = serve(&ctx, &format, request).await;
        assert!(log.contains("token%3D[FILTERED]%26page%3D2"), "{log}");
        assert!(!log.contains("s3cr3t"), "{log}");
    }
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

/// The span a handler runs in, before and after it waited, with `directives`.
async fn span_of_an_action(directives: &str) -> [Option<&'static str>; 2] {
    let (seen, mut found) = tokio::sync::mpsc::unbounded_channel();
    let name = || tracing::Span::current().metadata().map(|span| span.name());
    let handler = move || async move {
        let before = name();
        tokio::task::yield_now().await;
        seen.send([before, name()]).unwrap();
    };
    let app = axum::Router::new().route(
        "/",
        super::instrument(
            axum::routing::get(handler),
            Some(RouteInfo::new("api/notes", "show")),
            None,
        ),
    );
    let subscriber =
        tracing_subscriber::registry().with(tracing_subscriber::EnvFilter::new(directives));
    let guard = tracing::subscriber::set_default(subscriber);
    let request = Request::get("/").body(Body::empty()).unwrap();
    let response = app.oneshot(request).await.unwrap();
    drop(guard);
    assert_eq!(response.status(), 200);
    found.recv().await.expect("the handler ran")
}

#[tokio::test]
async fn an_action_runs_in_its_span_where_spans_are_on() {
    let action = Some("process_action.controller");
    assert_eq!(span_of_an_action("info").await, [action; 2]);
    assert_eq!(span_of_an_action("info,loco_rs::span=off").await, [None; 2]);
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
    // `query_log_request_id: true`.
    ctx.db.set_query_logs(super::sql::query_logs(true));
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

/// What the leaking handlers below are sent.
const PASSWORD: &str = "hunter2-leak";
const TOKEN: &str = "t0k-leak-55";
const PIN: &str = "pin-leak-9921";

#[derive(Debug, serde::Deserialize)]
struct Typed {
    #[allow(dead_code)]
    password: u64,
}

async fn typed_password(
    crate::controller::Json(_): crate::controller::Json<Typed>,
) -> Result<String> {
    Ok(String::new())
}

async fn typed_form(
    form: std::result::Result<axum::Form<Typed>, axum::extract::rejection::FormRejection>,
) -> Result<String> {
    drop(form?);
    Ok(String::new())
}

/// Reads a body itself, whatever its content type says. (The text of an
/// `Error::BadRequest` is the app's own answer: it is sent as it is.)
async fn read_by_hand(headers: HeaderMap, body: String) -> Result<String> {
    if headers.contains_key("x-form") {
        for (name, value) in url::form_urlencoded::parse(body.as_bytes()) {
            if name == "password" {
                return Err(crate::Error::Message(format!("no choice: {value}")));
            }
        }
    } else {
        serde_json::from_str::<Typed>(&body)?;
    }
    Ok(String::new())
}

#[derive(Debug, serde::Deserialize)]
struct Chosen {
    #[allow(dead_code)]
    password: Choice,
}

/// Its error quotes what is none of them.
#[derive(Debug, serde::Deserialize)]
enum Choice {
    One,
}

async fn chosen(crate::controller::Json(_): crate::controller::Json<Chosen>) -> Result<String> {
    Ok(String::new())
}

async fn literal(State(ctx): State<AppContext>, body: String) -> Result<String> {
    drop(body);
    loco_orm::raw::execute(&format!(
        "SELECT * FROM notes WHERE secret_code = '{PASSWORD}' AND nope = '{TOKEN}'"
    ))
    .run()
    .on(&ctx.db)
    .await?;
    Ok(String::new())
}

async fn upload(mut form: axum::extract::Multipart) -> Result<String> {
    let mut said = String::new();
    while let Some(field) = form.next_field().await.expect("field") {
        said = field.text().await.expect("text");
    }
    Err(crate::Error::string(&format!(
        "directory refused the login {said}"
    )))
}

async fn headers_error(headers: axum::http::HeaderMap) -> Result<String> {
    tracing::warn!(?headers, "seen");
    Err(crate::Error::string(&format!("refused: {headers:?}")))
}

async fn headers_panic(headers: axum::http::HeaderMap) -> Result<String> {
    panic!(
        "seen {:?} {:?}",
        headers["authorization"], headers["cookie"]
    )
}

async fn credential(State(ctx): State<AppContext>) -> Result<String> {
    let pin = ctx.credential("gateway.pin").expect("credential");
    Err(crate::Error::string(&format!(
        "cannot reach https://gateway.test/{pin}/charge"
    )))
}

async fn report(
    State(ctx): State<AppContext>,
    Json(body): Json<serde_json::Value>,
) -> Result<String> {
    let password = body["password"].as_str().expect("password");
    ctx.errors.report(
        &crate::Error::string("charge failed"),
        crate::context!(note = password, list = vec![password.to_string()]),
    );
    tracing::info!("secret: {password}, card_number={}", body["card_number"]);
    Err(crate::Error::string("it broke"))
}

/// Answers with all it was sent, in a statement's error and in its own.
async fn echo(State(ctx): State<AppContext>, request: axum::extract::Request) -> Result<String> {
    let (parts, body) = request.into_parts();
    let body = axum::body::to_bytes(body, usize::MAX).await.expect("body");
    let body = String::from_utf8_lossy(&body);
    let error = loco_orm::raw::execute(&format!(
        "SELECT 'path {}', nope FROM \"{}\"",
        parts.uri.path().replace('/', " "),
        body.replace('"', "'")
    ))
    .run()
    .on(&ctx.db)
    .await
    .expect_err("no such table");
    tracing::warn!("{error}");
    Err(crate::Error::Unauthorized(format!(
        "{} {:?} {body} {error}",
        parts.uri, parts.headers
    )))
}

/// Secrets in the headers, the query, the path and nested in the body, all of
/// them named again by a statement's error and by the error answered.
fn echoes() -> Vec<(&'static str, Request<Body>)> {
    let nested = format!(
        r#"{{"title":"shown-title","note":"about {PASSWORD}","user":{{"logins":[{{"password":"{PASSWORD}"}}],"token":{{"value":["{TOKEN}"]}}}},"card_number":4111222233334444}}"#
    );
    let request = |path: &str, body: &str| {
        Request::post(path.to_string())
            .header("content-type", "application/json")
            .header("content-length", body.len())
    };
    vec![
        (
            "headers",
            request("/leak/echo/shown-id", "{}")
                .header("x-api-key", TOKEN)
                .header("x-request-id", TOKEN)
                .header("proxy-authorization", format!("Bearer {PASSWORD}"))
                .header("cookie", format!("theme=dark; csrf_token={PIN}"))
                .body(Body::from("{}"))
                .expect("request"),
        ),
        (
            "query",
            request(
                &format!("/leak/echo/{PASSWORD}?user%5Bpassword%5D={PASSWORD}&token={TOKEN}&again={PIN}&otp={PIN}&page=shown-page"),
                "{}",
            )
            .body(Body::from("{}"))
            .expect("request"),
        ),
        (
            "path",
            request(&format!("/leak/reset/{TOKEN}"), "{}")
                .body(Body::from("{}"))
                .expect("request"),
        ),
        (
            "body",
            request("/leak/echo/shown-id", &nested)
                .body(Body::from(nested.clone()))
                .expect("request"),
        ),
    ]
}

/// Every way a secret got into text: the request that causes it.
fn leaks() -> Vec<(&'static str, Request<Body>)> {
    let json = "application/json";
    let form = "application/x-www-form-urlencoded";
    let body = format!(r#"{{"password":"{PASSWORD}","card_number":4111222233334444}}"#);
    let multipart = format!(
        "--b\r\nContent-Disposition: form-data; name=\"avatar\"; filename=\"a\"\r\n\r\nx\r\n\
         --b\r\nContent-Disposition: form-data; name=\"password\"\r\n\r\n{PASSWORD}\r\n--b--\r\n"
    );
    let post = |path: &'static str, content_type: &str, body: String| {
        let request = Request::post(path)
            .header("content-type", content_type)
            .header("content-length", body.len())
            .header("authorization", format!("Bearer {TOKEN}"))
            .header(
                "cookie",
                format!("theme=dark; _app_session={PIN}-0123456789"),
            )
            .body(Body::from(body))
            .expect("request");
        (path, request)
    };
    vec![
        post("/leak/typed", json, body.clone()),
        post("/leak/typed_form", form, format!("password={PASSWORD}")),
        post("/leak/literal", "text/plain", "x".to_string()),
        post("/leak/upload", "multipart/form-data; boundary=b", multipart),
        post("/leak/headers_error", json, "{}".to_string()),
        post("/leak/headers_panic", json, "{}".to_string()),
        post("/leak/credential", json, "{}".to_string()),
        post("/leak/report", json, body),
    ]
}

fn leaking_router(ctx: &AppContext) -> Router {
    use axum::routing::post;
    let route = |method| super::instrument(method, Some(RouteInfo::new("leak", "leak")), None);
    let router = Router::new()
        .route("/leak/typed", route(post(typed_password)))
        .route("/leak/typed_form", route(post(typed_form)))
        .route(
            "/leak/unlimited",
            route(post(typed_password)).layer(axum::extract::DefaultBodyLimit::disable()),
        )
        .route(
            "/leak/unlimited_form",
            route(post(typed_form)).layer(axum::extract::DefaultBodyLimit::disable()),
        )
        .route("/leak/chosen", route(post(chosen)))
        .route("/leak/by_hand", route(post(read_by_hand)))
        .route("/leak/literal", route(post(literal)))
        .route("/leak/written/{place}", route(post(written_in)))
        .route("/leak/upload", route(post(upload)))
        .route("/leak/headers_error", route(post(headers_error)))
        .route("/leak/headers_panic", route(post(headers_panic)))
        .route("/leak/credential", route(post(credential)))
        .route("/leak/report", route(post(report)))
        .route("/leak/echo/{id}", route(post(echo)))
        .route("/leak/reset/{reset_token}", route(post(echo)));
    let catch = crate::controller::middleware::catch_panic::CatchPanic { enable: true };
    let router =
        crate::controller::middleware::MiddlewareLayer::apply(&catch, router).expect("layer");
    crate::controller::scope_requests(router, ctx).with_state(ctx.clone())
}

/// Bodies a typed handler refuses with the value of a filtered field in the error, and that value.
fn refused_secrets() -> Vec<(&'static str, String, &'static [&'static str])> {
    vec![
        (
            "text",
            r#"{"password":"hunter2-leak"}"#.into(),
            &["hunter2"],
        ),
        ("a short text", r#"{"password":"q7z"}"#.into(), &["q7z"]),
        (
            "a negative number",
            r#"{"password":-918273}"#.into(),
            &["918273"],
        ),
        ("a fraction", r#"{"password":918.273}"#.into(), &["918.273"]),
        (
            "a long number",
            r#"{"password":918273645546372819001122}"#.into(),
            &["9182736", "9.182736"],
        ),
        ("a boolean", r#"{"password":true}"#.into(), &["`true`"]),
        (
            "a value sent twice",
            r#"{"password":"hunter2-leak","password":7}"#.into(),
            &["hunter2"],
        ),
        (
            "a body that ends early",
            r#"{"password":"hunter2-leak","#.into(),
            &["hunter2"],
        ),
        (
            "a body with more after it",
            r#"{"password":"hunter2-leak"} x"#.into(),
            &["hunter2"],
        ),
        (
            "a long body",
            format!(
                r#"{{"password":"hunter2-leak","rest":"{}"}}"#,
                "x".repeat(3 << 20)
            ),
            &["hunter2"],
        ),
    ]
}

#[tokio::test]
async fn no_value_of_a_filtered_field_is_in_the_error_of_a_refused_body() {
    let mut leaked = Vec::new();
    for (format, environment) in [
        (Format::Json, Environment::Production),
        (Format::Compact, Environment::Production),
        (Format::Rails, Environment::Development),
    ] {
        crate::logger::filter::install(None);
        for (what, body, secrets) in refused_secrets() {
            let ctx = context(format.clone(), environment.clone()).await;
            let request = Request::post("/leak/typed")
                .header("content-type", "application/json")
                .header("content-length", body.len())
                .body(Body::from(body))
                .expect("request");
            let buffer = Buffer::default();
            let subscriber = tracing_subscriber::registry()
                .with(crate::logger::init_layer(buffer.clone(), &format, false))
                .with(tracing_subscriber::EnvFilter::new("loco_rs=debug"));
            let guard = tracing::subscriber::set_default(subscriber);
            let response = leaking_router(&ctx)
                .oneshot(request)
                .await
                .expect("response");
            let status = response.status();
            let page = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("body");
            drop(guard);
            let (log, page) = (buffer.text(), String::from_utf8_lossy(&page).into_owned());
            assert!(status.is_client_error(), "{what}: {status}");
            for secret in secrets {
                for (place, text) in [("log", &log), ("page", &page)] {
                    if text.contains(secret) {
                        leaked.push(format!(
                            "{format:?}: {what}, in the {place}: {}",
                            text.chars().take(700).collect::<String>()
                        ));
                    }
                }
            }
        }
    }
    assert!(leaked.is_empty(), "{}", leaked.join("\n"));
}

/// Requests the first test has no place for: a path, headers, a body, and what
/// no log or page may hold.
type Refused = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
    String,
    &'static str,
);

fn refused_elsewhere() -> Vec<Refused> {
    const JSON: (&str, &str) = ("content-type", "application/json");
    const FORM: (&str, &str) = ("content-type", "application/x-www-form-urlencoded");
    let filler = "x".repeat(3 << 20);
    let json = r#"{"password":"hunter2-leak"}"#;
    vec![
        (
            "JSON after the first 2 MB",
            "/leak/unlimited",
            &[JSON],
            format!(r#"{{"rest":"{filler}","password":"hunter2-leak"}}"#),
            "hunter2",
        ),
        (
            "JSON with a number after the first 2 MB",
            "/leak/unlimited",
            &[JSON],
            format!(r#"{{"rest":"{filler}","password":-918273}}"#),
            "918273",
        ),
        (
            "a form after the first 2 MB",
            "/leak/unlimited_form",
            &[FORM],
            format!("rest={filler}&password=hunter2-leak"),
            "hunter2",
        ),
        (
            "a value longer than 2 MB",
            "/leak/unlimited",
            &[JSON],
            format!(r#"{{"password":"hunter2-leak{filler}"}}"#),
            "hunter2",
        ),
        (
            "more than 2 MB of values",
            "/leak/unlimited",
            &[JSON],
            format!(r#"{{"token":"{filler}","password":"hunter2-leak"}}"#),
            "hunter2",
        ),
        (
            "a form value longer than 2 MB",
            "/leak/unlimited_form",
            &[FORM],
            format!("password=hunter2-leak{filler}"),
            "hunter2",
        ),
        (
            "a value that does not end",
            "/leak/by_hand",
            &[JSON],
            r#"{"password":"hunter2-leak"#.into(),
            "hunter2",
        ),
        (
            "a long field of a multipart form",
            "/leak/upload",
            &[("content-type", "multipart/form-data; boundary=b")],
            format!(
                "--b\r\nContent-Disposition: form-data; name=\"password\"\r\n\r\nhunter2-leak{}\r\n--b--\r\n",
                &filler[..1 << 20]
            ),
            "hunter2",
        ),
        (
            "only blanks",
            "/leak/typed",
            &[JSON],
            r#"{"password":"   "}"#.into(),
            "\"   ",
        ),
        (
            "a tab",
            "/leak/typed",
            &[JSON],
            r#"{"password":"\t\t"}"#.into(),
            "\\t",
        ),
        (
            "blanks that are no choice",
            "/leak/chosen",
            &[JSON],
            r#"{"password":"   "}"#.into(),
            "`   `",
        ),
        (
            "declared JSON read by hand",
            "/leak/by_hand",
            &[JSON],
            json.into(),
            "hunter2",
        ),
        (
            "no content type",
            "/leak/by_hand",
            &[],
            json.into(),
            "hunter2",
        ),
        (
            "text",
            "/leak/by_hand",
            &[("content-type", "text/plain; charset=utf-8")],
            format!("\n {json}"),
            "hunter2",
        ),
        (
            "any bytes",
            "/leak/by_hand",
            &[("content-type", "application/octet-stream")],
            json.into(),
            "hunter2",
        ),
        (
            "a form called text",
            "/leak/by_hand",
            &[("content-type", "text/plain"), ("x-form", "1")],
            "title=a&password=hunter2-leak".into(),
            "hunter2",
        ),
    ]
}

#[tokio::test]
async fn no_value_of_a_filtered_field_is_in_an_error_wherever_it_was_in_the_body() {
    let mut leaked = Vec::new();
    for (format, environment) in [
        (Format::Json, Environment::Production),
        (Format::Compact, Environment::Production),
        (Format::Rails, Environment::Development),
    ] {
        crate::logger::filter::install(None);
        for (what, path, headers, body, secret) in refused_elsewhere() {
            for chunk in [1 << 16, usize::MAX] {
                let ctx = context(format.clone(), environment.clone()).await;
                let mut request = Request::post(path);
                for (name, value) in headers {
                    request = request.header(*name, *value);
                }
                // As it arrives from a socket, and at once.
                let chunks: Vec<_> = body
                    .as_bytes()
                    .chunks(chunk)
                    .map(|chunk| Ok::<_, std::io::Error>(axum::body::Bytes::copy_from_slice(chunk)))
                    .collect();
                let body = Body::from_stream(futures_util::stream::iter(chunks));
                let buffer = Buffer::default();
                let subscriber = tracing_subscriber::registry()
                    .with(crate::logger::init_layer(buffer.clone(), &format, false))
                    .with(tracing_subscriber::EnvFilter::new("loco_rs=debug"));
                let guard = tracing::subscriber::set_default(subscriber);
                let response = leaking_router(&ctx)
                    .oneshot(request.body(body).expect("request"))
                    .await
                    .expect("response");
                let status = response.status();
                let page = axum::body::to_bytes(response.into_body(), usize::MAX)
                    .await
                    .expect("body");
                drop(guard);
                assert!(
                    !status.is_success() && status != StatusCode::PAYLOAD_TOO_LARGE,
                    "{what}: {status}"
                );
                let (log, page) = (buffer.text(), String::from_utf8_lossy(&page).into_owned());
                for (place, text) in [("log", &log), ("page", &page)] {
                    if text.contains(secret) {
                        leaked.push(format!("{format:?}: {what}, in the {place}"));
                    }
                }
            }
        }
    }
    leaked.dedup();
    assert!(leaked.is_empty(), "{}", leaked.join("\n"));
}

/// Keeps the line of each request, as every layer gets it.
#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<String>>>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Lines {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        struct Record<'a>(&'a Lines);
        impl tracing::field::Visit for Record<'_> {
            fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
                if field.name() == "record" {
                    self.0 .0.lock().unwrap().push(value.to_string());
                }
            }
            fn record_debug(&mut self, _: &tracing::field::Field, _: &dyn std::fmt::Debug) {}
        }
        event.record(&mut Record(self));
    }
}

/// The console makes a request's block from the record. It must be the block
/// of the line, from which every secret was taken.
#[tokio::test]
async fn the_block_of_a_request_is_the_one_its_line_describes() {
    crate::logger::filter::install(None);
    let ctx = context(Format::Rails, Environment::Development).await;
    let ordinary = |path: &str, body: &str| {
        Request::post(path.to_string())
            .header("content-type", "application/json")
            .header("content-length", body.len())
            .body(Body::from(body.to_string()))
            .expect("request")
    };
    let mut requests = vec![
        // The first one tells that there is a console with blocks.
        ("first", ordinary("/leak/echo/shown-id", "{}")),
        (
            "ordinary",
            ordinary(
                "/leak/echo/shown-id?page=2",
                r#"{"title":"a \"b\" \n c","price":1.50,"big":18446744073709551615}"#,
            ),
        ),
        // Of a value this short, the text of a block does not tell where it is alone.
        (
            "a short number",
            ordinary("/leak/echo/shown-id", r#"{"otp":73,"count":73}"#),
        ),
    ];
    requests.extend(leaks());
    requests.extend(echoes());
    for (what, request) in requests {
        let (buffer, lines) = (Buffer::default(), Lines::default());
        let subscriber = tracing_subscriber::registry()
            .with(crate::logger::init_layer(
                buffer.clone(),
                &Format::Rails,
                false,
            ))
            .with(lines.clone());
        let guard = tracing::subscriber::set_default(subscriber);
        leaking_router(&ctx)
            .oneshot(request)
            .await
            .expect("response");
        drop(guard);
        let line = lines.0.lock().unwrap().pop().expect("a line");
        let record: super::RequestRecord = serde_json::from_str(&line).expect("json");
        let log = buffer.text();
        assert!(log.contains(&record.block()), "{what}: {line}\n{log}");
        for secret in [PASSWORD, TOKEN, PIN, "4111222233334444"] {
            assert!(!log.contains(secret), "{what}: {log}");
        }
    }
}

/// What a sink got, whole.
#[derive(Clone, Default)]
struct Reported(Arc<Mutex<Vec<crate::error_reporter::ErrorReport>>>);

impl crate::error_reporter::ErrorSink for Reported {
    fn name(&self) -> &'static str {
        "reported"
    }
    fn report(&self, report: &crate::error_reporter::ErrorReport) {
        self.0.lock().expect("lock").push(report.clone());
    }
}

async fn assert_nothing_leaks(format: Format, environment: Environment) {
    for level in [
        crate::logger::LogLevel::Debug,
        crate::logger::LogLevel::Info,
    ] {
        assert_nothing_leaks_at(level, format.clone(), environment.clone()).await;
    }
}

async fn assert_nothing_leaks_at(
    level: crate::logger::LogLevel,
    format: Format,
    environment: Environment,
) {
    crate::logger::filter::install(None);
    let mut ctx = context(format.clone(), environment.clone()).await;
    ctx.config.logger.level = level;
    ctx.errors =
        crate::error_reporter::ErrorReporter::new(vec!["log".to_string(), "reported".to_string()]);
    let reported = Reported::default();
    ctx.errors.register(reported.clone());
    ctx.config.credentials =
        crate::credentials::Credentials::from_yaml(&format!("gateway:\n  pin: {PIN}\n"))
            .expect("credentials");
    for (path, request) in leaks().into_iter().chain(echoes()) {
        let buffer = Buffer::default();
        let subscriber = tracing_subscriber::registry()
            .with(crate::logger::init_layer(buffer.clone(), &format, false))
            .with(tracing_subscriber::EnvFilter::new(
                "loco_rs=debug,loco_orm=debug,sqlx=debug",
            ));
        let guard = tracing::subscriber::set_default(subscriber);
        let response = leaking_router(&ctx)
            .oneshot(request)
            .await
            .expect("response");
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("body");
        drop(guard);
        let body = String::from_utf8_lossy(&body);
        let log = buffer.text();
        let reports = format!("{:?}", reported.0.lock().expect("lock"));
        assert!(!status.is_success(), "{path}");
        assert!(!log.is_empty(), "{path}");
        for (place, text) in [
            ("log", &log),
            ("page", &body.into_owned()),
            ("report", &reports),
        ] {
            for secret in [PASSWORD, TOKEN, PIN, "4111222233334444"] {
                assert!(
                    !text.contains(secret),
                    "{format:?} {environment}: {secret} from {path} in the {place}:\n{text}"
                );
            }
        }
        if matches!(format, Format::Json) {
            for line in log.lines() {
                serde_json::from_str::<serde_json::Value>(line).expect(line);
            }
            for shown in ["shown-title", "shown-page", "shown-id"] {
                let sent = match path {
                    "body" => shown != "shown-page",
                    "query" => shown == "shown-page",
                    "headers" => shown == "shown-id",
                    _ => false,
                };
                assert!(!sent || log.contains(shown), "{shown} from {path}:\n{log}");
            }
        }
    }
    assert!(!reported.0.lock().expect("lock").is_empty());
}

/// What a closure given to `spawn_blocking` may say: it does not know which
/// request or job it works for.
async fn elsewhere(said: String) -> String {
    tokio::task::spawn_blocking(move || {
        let line = format!("got {said}\n");
        let line = super::scrub::line(&line, |line| line.into(), false).into_owned();
        line + &super::scrub::text(&format!("could not use {said}"))
    })
    .await
    .expect("blocking")
}

async fn echo_elsewhere(request: axum::extract::Request) -> String {
    let (parts, body) = request.into_parts();
    let body = axum::body::to_bytes(body, usize::MAX).await.expect("body");
    let mut said = vec![parts.uri.to_string(), String::from_utf8_lossy(&body).into()];
    for value in parts.headers.values() {
        said.push(value.to_str().expect("text").to_string());
    }
    let mut clean = String::new();
    for said in said {
        clean += &elsewhere(said).await;
    }
    clean
}

#[tokio::test]
async fn a_blocking_thread_does_not_show_what_the_request_sent() {
    crate::logger::filter::install(None);
    let secret = "zq8-elsewhere-1";
    let request = |path: &str| Request::post(path.to_string());
    let json = format!(r#"{{"user":{{"password":"{secret}"}}}}"#);
    let multipart = format!(
        "--b\r\nContent-Disposition: form-data; name=\"password\"\r\n\r\n{secret}\r\n--b--\r\n"
    );
    let sized = |mime: &str, body: String| {
        request("/a/1")
            .header("content-type", mime)
            .header("content-length", body.len())
            .body(Body::from(body))
    };
    let empty = Body::empty;
    for sent in [
        sized("application/json", json.clone()),
        sized(
            "application/x-www-form-urlencoded",
            format!("token={secret}"),
        ),
        sized("multipart/form-data; boundary=b", multipart),
        request("/a/1").body(Body::from(json)),
        request(&format!("/a/1?token={secret}")).body(empty()),
        request(&format!("/reset/{secret}")).body(empty()),
        request("/a/1")
            .header("authorization", format!("Bearer {secret}"))
            .body(empty()),
        request("/a/1").header("x-api-key", secret).body(empty()),
        request("/a/1")
            .header("cookie", format!("theme=dark; sid={secret}"))
            .body(empty()),
    ] {
        let sent = sent.expect("request");
        let what = format!("{sent:?}");
        let ctx = context(Format::Compact, Environment::Production).await;
        let route = || {
            super::instrument(
                axum::routing::any(echo_elsewhere),
                Some(RouteInfo::new("a", "b")),
                None,
            )
        };
        let router = Router::new()
            .route("/a/{id}", route())
            .route("/reset/{reset_token}", route());
        let answer = crate::controller::scope_requests(router, &ctx)
            .oneshot(sent)
            .await
            .expect("response");
        let body = axum::body::to_bytes(answer.into_body(), usize::MAX)
            .await
            .expect("body");
        let body = String::from_utf8_lossy(&body);
        assert!(body.contains("[FILTERED]"), "{what}\n{body}");
        assert!(!body.contains(secret), "{what}\n{body}");
    }
    // It is known as long as the request is served.
    assert!(elsewhere(secret.to_string()).await.contains(secret));
}

#[tokio::test]
async fn a_blocking_thread_does_not_show_what_a_job_was_given() {
    let secret = "zq8-of-a-job-1";
    let secrets = super::scrub::secrets(&serde_json::json!({ "password": secret }));
    let said = super::scrub::with_secrets_of_job(secrets, elsewhere(secret.to_string())).await;
    assert!(!said.contains(secret), "{said}");
    assert!(elsewhere(secret.to_string()).await.contains(secret));
}

/// A tracing layer of the app gets the statement as the log has it.
#[tokio::test]
async fn a_statement_loses_a_secret_that_stands_for_a_name() {
    let secrets = super::scrub::secrets(&serde_json::json!({ "password": "zq8canary" }));
    let clean = super::scrub::with_secrets_of_job(secrets, async {
        [
            r#"SELECT * FROM "zq8canary""#,
            r#"SELECT * FROM "old_zq8canary" WHERE a = 'b'"#,
            "SELECT zq8canary FROM notes",
            "SELECT * FROM notes WHERE a = 'zq8canary'",
        ]
        .map(super::scrub::statement)
    })
    .await;
    assert_eq!(
        clean.each_ref().map(Option::as_deref),
        [
            Some(r#"SELECT * FROM "[FILTERED]""#),
            Some(r#"SELECT * FROM "old_[FILTERED]" WHERE a = 'b'"#),
            Some("SELECT [FILTERED] FROM notes"),
            None,
        ]
    );
}

#[tokio::test]
async fn nothing_leaks_in_compact_production() {
    assert_nothing_leaks(Format::Compact, Environment::Production).await;
}

#[tokio::test]
async fn nothing_leaks_in_json_production() {
    assert_nothing_leaks(Format::Json, Environment::Production).await;
}

#[tokio::test]
async fn nothing_leaks_in_rails_development() {
    assert_nothing_leaks(Format::Rails, Environment::Development).await;
}

#[tokio::test]
async fn nothing_leaks_in_pretty_development() {
    assert_nothing_leaks(Format::Pretty, Environment::Development).await;
}

/// A word between double quotes is a name to the database, so it is no literal
/// of the statement.
#[tokio::test]
async fn a_filtered_value_written_as_a_name_is_not_shown() {
    name_is_not_shown(None).await;
}

/// PostgreSQL quotes a name in its errors, cuts it to 63 bytes and turns one
/// without quotes into small letters.
#[tokio::test]
#[cfg(feature = "postgres")]
async fn a_filtered_value_written_as_a_postgres_name_is_not_shown() {
    let (url, _container) = crate::tests_cfg::postgres::setup_postgres_database().await;
    let db = loco_orm::Db::connect(&url).await.expect("connect");
    loco_orm::raw::execute("CREATE TABLE notes (title text)")
        .run()
        .on(&db)
        .await
        .expect("table");
    name_is_not_shown(Some(db)).await;
}

async fn name_is_not_shown(db: Option<loco_orm::Db>) {
    crate::logger::filter::install(None);
    // Nothing else in a log has these letters.
    let values = [
        "zqheadtailqz".to_string(),
        "Zq7\"mZq-one".to_string(),
        "ZqHeadTailZq".to_string(),
        "zq8-".repeat(20),
        "zq8\"".repeat(20),
        "zq8\u{e9}".repeat(20),
    ];
    for (format, environment) in [
        (Format::Rails, Environment::Development),
        (Format::Json, Environment::Development),
        (Format::Rails, Environment::Production),
        (Format::Json, Environment::Production),
    ] {
        let mut ctx = context(format.clone(), environment.clone()).await;
        if let Some(db) = &db {
            ctx.db = db.clone();
            super::sql::install(&ctx.db, &ctx.config, &environment);
        }
        for (value, place, accept) in values.iter().flat_map(|value| {
            ["name", "column", "bare"]
                .into_iter()
                .flat_map(move |place| {
                    ["text/html", "application/json"].map(|accept| (value, place, accept))
                })
        }) {
            // Without quotes only a word is a name.
            if place == "bare" && !value.bytes().all(|b| b.is_ascii_alphanumeric()) {
                continue;
            }
            let body = serde_json::json!({ "password": value }).to_string();
            let request = Request::post(format!("/leak/written/{place}"))
                .header("content-type", "application/json")
                .header("accept", accept)
                .body(Body::from(body))
                .expect("request");
            let buffer = Buffer::default();
            let subscriber = tracing_subscriber::registry()
                .with(crate::logger::init_layer(buffer.clone(), &format, false))
                .with(tracing_subscriber::EnvFilter::new(
                    "loco_rs=debug,loco_orm=debug",
                ));
            let guard = tracing::subscriber::set_default(subscriber);
            let response = leaking_router(&ctx)
                .oneshot(request)
                .await
                .expect("response");
            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
            let page = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .expect("body");
            drop(guard);
            let page = String::from_utf8_lossy(&page);
            assert!(!page.to_lowercase().contains("zq"), "{place} {page}");
            let log = buffer.text();
            assert!(!log.to_lowercase().contains("zq"), "{place} {log}");
        }
    }
}

/// Raw SQL and texts that hold a password as it was sent.
async fn written_in(
    axum::extract::Path(place): axum::extract::Path<String>,
    State(ctx): State<AppContext>,
    Json(body): Json<serde_json::Value>,
) -> Result<String> {
    let password = body["password"].as_str().expect("password");
    let name = password.replace('"', "\"\"");
    let sql = match place.as_str() {
        "like" => format!("SELECT nope FROM notes WHERE title LIKE '%{password}%' LIMIT 5"),
        "debug" => format!("SELECT nope FROM notes WHERE title = {password:?}"),
        "bare" => format!("SELECT nope FROM notes ORDER BY {password}"),
        "name" => format!("SELECT \"{name}\".x, \"{name}\" FROM notes"),
        "column" => format!("SELECT \"{name}\" FROM notes"),
        _ => format!("SELECT nope FROM notes WHERE title = 'first' AND secret_code = '{password}'"),
    };
    if place == "text" {
        let encoded: String = url::form_urlencoded::byte_serialize(password.as_bytes()).collect();
        tracing::warn!("password={password} and secret_code = '{password}'");
        tracing::warn!(%sql, note = ?password, "{encoded} {}", encoded.replace("%D", "%d"));
        return Err(crate::Error::Message(format!(
            "cannot run {sql}: {encoded}"
        )));
    }
    let error = loco_orm::raw::execute(&sql)
        .run()
        .on(&ctx.db)
        .await
        .expect_err("refused");
    tracing::warn!(%error, ?error, "{error} {error:?}");
    Err(error.into())
}

#[tokio::test]
async fn no_part_of_a_filtered_value_is_left_whatever_it_holds() {
    crate::logger::filter::install(None);
    // Each piece has a letter that nothing else in a log has.
    let values = [
        "\u{436}HZQ\"\\'\u{e9}+ ..\u{449}TZQ",
        "\u{436}HZQ' OR \u{449}TZQ = '\u{e9}",
        "\u{436}HZQ', '\u{449}TZQ",
        "\u{436}HZQ'; \u{449}TZQ -- ",
        "\u{436}HZQ\\'\u{449}TZQ",
        "\u{436}HZQ\"\u{449}TZQ",
        "\u{436}HZQ''\u{449}TZQ",
        "\u{436}HZQ\n'\r\n\t\u{449}TZQ",
        "\u{436}HZQ%27'%20\u{449}TZQ%",
        "\u{436}HZQ \u{449}TZQ",
        "\u{436}HZQ`$a$'$\u{449}TZQ",
        "\u{436}'\u{449}",
        "'\u{436}",
        "\u{436}'",
        "\u{436}\"'\u{449}",
        "\u{436}' \u{449}'",
    ];
    for (format, environment) in [
        (Format::Rails, Environment::Development),
        (Format::Compact, Environment::Production),
        (Format::Json, Environment::Production),
    ] {
        let ctx = context(format.clone(), environment.clone()).await;
        let mut left = Vec::new();
        for place in ["equal", "like", "debug", "bare", "text"] {
            for value in values {
                let body = serde_json::json!({ "password": value }).to_string();
                let buffer = Buffer::default();
                let subscriber = tracing_subscriber::registry()
                    .with(crate::logger::init_layer(buffer.clone(), &format, false))
                    .with(tracing_subscriber::EnvFilter::new(
                        "loco_rs=debug,loco_orm=debug,sqlx=debug",
                    ));
                let guard = tracing::subscriber::set_default(subscriber);
                let request = Request::post(format!("/leak/written/{place}"))
                    .header("content-type", "application/json")
                    .header("content-length", body.len())
                    .body(Body::from(body))
                    .expect("request");
                let response = leaking_router(&ctx)
                    .oneshot(request)
                    .await
                    .expect("response");
                assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
                let page = axum::body::to_bytes(response.into_body(), usize::MAX)
                    .await
                    .expect("body");
                drop(guard);
                let page = String::from_utf8_lossy(&page).into_owned();
                let log = buffer.text();
                assert!(log.contains("[FILTERED]"), "{place} {value:?}\n{log}");
                for text in [log, page] {
                    let low = text.to_lowercase();
                    let pieces = [
                        "hzq", "tzq", "\u{436}", "\u{449}", "\u{e9}", "%d0%", "%d1%", "\\u{4",
                        "\\u04",
                    ];
                    if let Some(at) = pieces.iter().find_map(|piece| low.find(piece)) {
                        let near: String = low[at..].chars().take(50).collect();
                        left.push(format!("{place} {value:?}: {near:?}"));
                    }
                }
            }
        }
        assert!(left.is_empty(), "{format:?}:\n{}", left.join("\n"));
    }
}

#[tokio::test]
async fn a_job_reports_no_value_of_a_filtered_argument() {
    let arguments = serde_json::json!({ "tokens": [TOKEN], "post": 7 });
    let context = super::scrub::with_secrets_of_job(super::scrub::secrets(&arguments), async {
        super::filtered_context(crate::context!(note = TOKEN, post = 7))
    })
    .await;
    assert_eq!(context["note"], "[FILTERED]");
    assert_eq!(context["post"], 7);
}

#[tokio::test]
async fn a_line_is_built_only_for_a_log_that_takes_its_level() {
    let ctx = context(Format::Json, Environment::Production).await;
    for (filter, request, status, built) in [
        ("loco_rs=warn", untitled(), 422, false),
        ("loco_rs=info", untitled(), 422, true),
        ("loco_rs=warn", get_request("/api/broken"), 500, true),
    ] {
        super::LINE.take();
        let (answered, _, log) = serve_filtered(&ctx, &Format::Json, filter, request).await;
        assert_eq!(answered, status);
        assert_eq!(log.contains(r#""event":"request""#), built, "{log}");
        assert_eq!(!super::LINE.take().is_empty(), built, "{filter} {status}");
    }
}
