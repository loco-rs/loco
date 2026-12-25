//! What the app is doing, in one Rails-style block per request.
//!
//! Each request gets one [`State`], held in a task-local while it runs. The
//! route it matched, its parameters, the SQL it sent, the jobs it enqueued and
//! the error it answered with are collected into it, and one event on the
//! [`REQUEST_TARGET`] target is written when it completes. `logger.format`
//! decides how that event prints (see [`crate::logger`]).
//!
//! The work shows as tracing spans an exporter can read:
//! `process_action.controller`, `sql.orm`, `perform.job` and `deliver.mailer`.

mod debug_page;
pub mod filter;
pub mod format;
mod record;
pub mod scrub;
mod secrets;
#[cfg(loco_db)]
pub mod sql;
#[cfg(all(test, feature = "testing", loco_db))]
mod tests;

use std::{
    future::Future,
    panic::Location,
    sync::{atomic::Ordering, Arc, Mutex, Once},
    time::Instant,
};

use axum::{
    body::{Body, HttpBody as _},
    extract::{RawPathParams, Request},
    http::{header, HeaderMap, Method},
    response::{IntoResponse, Response},
    routing::MethodRouter,
    RequestExt as _,
};
use futures_util::future::BoxFuture;
use serde::Serialize;
use serde_json::{Map, Value};
use tracing::Instrument as _;

pub use record::RequestRecord;
#[cfg(loco_db)]
pub use record::SqlEntry;

use crate::{
    config::Config,
    controller::{
        middleware::{
            format::RespondTo,
            remote_ip::RemoteIP,
            request_id::LocoRequestId,
            steps::{Next, Step, Steps},
        },
        RouteInfo,
    },
    environment::Environment,
    error_reporter::ErrorReporter,
    logger::Format,
};

/// The tracing target of the one event each request writes.
pub const REQUEST_TARGET: &str = "loco_rs::request";

/// The statements kept in one request's record; more are only counted.
#[cfg(loco_db)]
const MAX_SQL: usize = 200;
/// The largest request body read to log its parameters.
const MAX_PARAMS_BODY: u64 = 64 * 1024;

/// One request (or nothing, outside a request).
struct State {
    /// Whether SQL, jobs and parameters are recorded, or only the error.
    collect: bool,
    /// Whether every log gets the request's line.
    in_every_log: bool,
    record: Mutex<RequestRecord>,
    /// The values it sent under filtered names, for [`scrub::text`].
    secrets: secrets::Secrets,
    /// The app already called `errors.report` while handling the request.
    reported: std::sync::atomic::AtomicBool,
}

impl State {
    fn record(&self) -> std::sync::MutexGuard<'_, RequestRecord> {
        self.record
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

tokio::task_local! {
    static CURRENT: Arc<State>;
}

/// The request being served, for work that outlives it.
#[cfg(loco_db)]
pub struct Serving(Arc<State>);

/// The request being served; `None` outside one.
#[cfg(loco_db)]
pub fn current() -> Option<Serving> {
    CURRENT.try_with(|state| Serving(state.clone())).ok()
}

#[cfg(loco_db)]
impl Serving {
    /// Runs `future` as part of this request.
    pub async fn scope<F: std::future::Future>(self, future: F) -> F::Output {
        CURRENT.scope(self.0, future).await
    }
}

/// Run `f` on the current request's record, if this is a request that is being
/// recorded.
fn collecting<R>(f: impl FnOnce(&mut RequestRecord) -> R) -> Option<R> {
    CURRENT
        .try_with(|state| state.collect.then(|| f(&mut state.record())))
        .ok()
        .flatten()
}

/// Whether statements, jobs and mail are being recorded for a request.
pub fn is_collecting() -> bool {
    CURRENT.try_with(|state| state.collect).unwrap_or(false)
}

/// Whether `config` asks for the request log: `format: rails` or `json`, or
/// development (whose log file and error page read it).
pub fn wants_request_log(config: &Config, environment: &Environment) -> bool {
    let structured = |format: &Format| matches!(format, Format::Rails | Format::Json);
    *environment == Environment::Development
        || (config.logger.enable && structured(&config.logger.format))
        || config
            .logger
            .file_appender
            .as_ref()
            .is_some_and(|file| file.enable && structured(&file.format))
}

/// Whether every log `config` writes to has a line for each request, so that
/// what the line says need not be an event as well.
fn every_log_is_structured(config: &Config) -> bool {
    let file = config.logger.file_appender.as_ref();
    let mut formats = config
        .logger
        .enable
        .then_some(&config.logger.format)
        .into_iter()
        .chain(file.filter(|file| file.enable).map(|file| &file.format))
        .peekable();
    formats.peek().is_some() && formats.all(|format| matches!(format, Format::Rails | Format::Json))
}

/// Whether the request being served gets its line in every log, also when it
/// did not fail.
pub fn every_log_has_the_line() -> bool {
    CURRENT
        .try_with(|state| state.collect && state.in_every_log)
        .unwrap_or(false)
        && tracing::enabled!(target: "loco_rs::request", tracing::Level::INFO)
}

#[cfg(loco_db)]
fn add_sql(entry: SqlEntry) {
    collecting(|record| {
        record.queries += 1;
        record.db_ms += entry.ms;
        if record.sql.len() < MAX_SQL {
            record.sql.push(entry);
        }
    });
}

/// The line a job is logged as when queued, `NotifyJob (post 7)`: built only
/// while a request is being recorded.
pub fn describe_job<A: Serialize + ?Sized>(name: &str, args: &A) -> Option<String> {
    if !is_collecting() {
        return None;
    }
    let type_name = std::any::type_name::<A>();
    let subject = type_name
        .rsplit("::")
        .next()
        .unwrap_or(type_name)
        .to_ascii_lowercase();
    // A plain JSON value has no name worth printing.
    let subject = if subject == "value" {
        String::new()
    } else {
        format!("{subject} ")
    };
    // Only an id is shown: any other argument may hold what the log must not
    // (a mail job's argument is the whole message).
    Some(match serde_json::to_value(args).ok()? {
        Value::Number(id) => format!("{name} ({id})"),
        // A record, queued as `gid://<app>/<Model>/<key>`.
        Value::Object(fields) if fields.contains_key("_aj_globalid") => {
            let mut parts = fields["_aj_globalid"]
                .as_str()
                .unwrap_or_default()
                .rsplit('/');
            match (parts.next(), parts.next()) {
                (Some(key), Some(model)) => {
                    format!("{name} ({} {key})", model.to_ascii_lowercase())
                }
                _ => name.to_string(),
            }
        }
        Value::Object(fields) => match fields.get("id") {
            Some(Value::Number(id)) => format!("{name} ({subject}{id})"),
            Some(Value::String(id)) => format!("{name} ({subject}{id})"),
            _ => name.to_string(),
        },
        _ => name.to_string(),
    })
}

/// A job was queued (or run in place) by the current request.
pub fn job_enqueued(description: Option<String>) {
    if let Some(description) = description {
        collecting(|record| record.jobs.push(description));
    }
}

/// The current request delivered mail.
#[cfg(feature = "mailer")]
pub fn mail_delivered(subject: &str, started: Instant) {
    collecting(|record| {
        record.mails.push(format!(
            "Delivered mail: {subject} ({:.1}ms)",
            millis(started)
        ));
    });
}

/// Count `started.elapsed()` as time spent rendering views.
pub fn view_rendered(started: Instant) {
    collecting(|record| *record.views_ms.get_or_insert(0.0) += millis(started));
}

/// Remember where the error being raised comes from.
pub fn error_raised(at: &'static Location<'static>) {
    // An absolute path is a dependency or the standard library (`map_err(Into::into)`
    // reports a line of `core`), not the app.
    if std::path::Path::new(at.file()).is_absolute() {
        return;
    }
    let _ = CURRENT.try_with(|state| {
        state.record().error_source = Some(format!("{}:{}", at.file(), at.line()));
    });
}

/// Remember the error the request answers with, which holds no secret, and its
/// details and causes when only the request's line will have them.
pub fn error_answered(message: String, details: Option<(String, Option<String>)>) {
    let _ = CURRENT.try_with(|state| {
        let mut record = state.record();
        // `catch_panic` answers a panic with a bare internal server error.
        if !record
            .error
            .as_deref()
            .is_some_and(|e| e.starts_with("panic: "))
        {
            record.error = Some(message);
            (record.error_details, record.error_causes) = match details {
                Some((details, causes)) => (Some(details), causes),
                None => (None, None),
            };
        }
    });
}

/// An error report's context with filtered names masked, and the values the
/// running request or job received under them, whatever name they have here.
pub fn filtered_context(context: Map<String, Value>) -> Map<String, Value> {
    match scrub::json(filter::filtered(Value::Object(context))) {
        Value::Object(context) => context,
        _ => Map::new(),
    }
}

/// The app reported an error while handling the current request.
pub fn mark_reported() {
    let _ = CURRENT.try_with(|state| state.reported.store(true, Ordering::Relaxed));
}

/// The request being served has the id `id`.
pub fn request_identified(id: &str) {
    let _ = CURRENT.try_with(|state| state.record().request_id = Some(id.to_string()));
}

/// The id of the request being served.
pub fn served_request_id() -> Option<String> {
    CURRENT
        .try_with(|state| state.record().request_id.clone())
        .ok()
        .flatten()
}

/// The request's id, route and path, for an error report made while it runs.
pub fn request_context() -> Option<Map<String, Value>> {
    CURRENT
        .try_with(|state| {
            let record = state.record();
            let mut context = Map::new();
            let mut set = |name: &str, value: Option<&str>| {
                if let Some(value) = value {
                    context.insert(name.to_string(), value.into());
                }
            };
            set("request_id", record.request_id.as_deref());
            set("controller", record.controller.as_deref());
            set("action", record.action.as_deref());
            set("method", Some(&record.method));
            set("path", Some(&record.path));
            context
        })
        .ok()
}

fn millis(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * 1000.0
}

/// What the outermost layer needs to observe requests.
#[derive(Clone)]
pub struct Observe {
    pub(crate) collect: bool,
    in_every_log: bool,
    pub(crate) debug_page: bool,
    pub(crate) reporter: ErrorReporter,
}

impl Observe {
    pub(crate) fn new(config: &Config, environment: &Environment, reporter: ErrorReporter) -> Self {
        let debug_page =
            *environment == Environment::Development && config.errors.debug_page.unwrap_or(true);
        if debug_page {
            record_panic_locations();
        }
        Self {
            collect: wants_request_log(config, environment),
            in_every_log: every_log_is_structured(config),
            debug_page,
            reporter,
        }
    }
}

/// In development, a panic in a handler leaves its location for the error
/// page. Chains to the hook already installed.
fn record_panic_locations() {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if let Some(at) = info.location() {
                let source = format!("{}:{}", at.file(), at.line());
                let message = scrub::panic_message(info.payload()).map(scrub::text);
                let _ = CURRENT.try_with(|state| {
                    // The hook may run while the record is locked.
                    if let Ok(mut record) = state.record.try_lock() {
                        record.error_source = Some(source);
                        record.error = Some(format!(
                            "panic: {}",
                            message.unwrap_or_else(|| "unknown".to_string())
                        ));
                    }
                });
            }
            previous(info);
        }));
    });
}

/// Writes the request's event once, also when the request future is dropped
/// (the client went away).
struct Finish {
    state: Arc<State>,
    started: Instant,
    done: bool,
}

impl Finish {
    fn finish(&mut self, status: u16, request_id: Option<String>) {
        self.done = true;
        let enabled = self.state.collect
            && tracing::enabled!(target: "loco_rs::request", tracing::Level::ERROR);
        let mut record = self.state.record();
        record.status = status;
        record.duration_ms = millis(self.started);
        if record.request_id.is_none() {
            record.request_id = request_id;
        }
        record.timestamp = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
        record.event = "request".into();
        record.level = if status >= 500 { "ERROR" } else { "INFO" }.into();
        let line = enabled.then(|| serde_json::to_string(&*record));
        // A layer may ask for the record while it writes the event.
        drop(record);
        if let Some(Ok(line)) = line {
            emit(status, &line);
        }
    }
}

impl Drop for Finish {
    fn drop(&mut self) {
        if !self.done {
            // nginx's "client closed request"
            self.finish(499, None);
        }
    }
}

fn emit(status: u16, record: &str) {
    if status >= 500 {
        tracing::error!(target: "loco_rs::request", record);
    } else {
        tracing::info!(target: "loco_rs::request", record);
    }
}

/// Whether a request is being served.
pub fn is_serving() -> bool {
    CURRENT.try_with(|_| ()).is_ok()
}

/// Run one request with its [`State`], then write its event, report a server
/// error and, in development, answer it with the debug page.
pub async fn observe<F>(
    observe: &Observe,
    req: Request,
    serve: impl FnOnce(Request) -> F,
) -> Response
where
    F: Future<Output = Response>,
{
    // `scope_requests` is applied again after `after_routes`: the outer
    // application already observes this request.
    if is_serving() {
        return serve(req).await;
    }
    let collect = observe.collect
        && (observe.debug_page
            || tracing::enabled!(target: "loco_rs::request", tracing::Level::ERROR));
    let wants_json = observe.debug_page && debug_page::wants_json(&req);
    let record = RequestRecord {
        method: req.method().to_string(),
        path: masked_uri(&req),
        format: request_format(&req).into(),
        remote_ip: req
            .extensions()
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map(|info| info.0.ip().to_string()),
        ..RequestRecord::default()
    };
    let secrets = secrets::Secrets::new(&req);
    let state = Arc::new(State {
        collect,
        in_every_log: observe.in_every_log,
        record: Mutex::new(record),
        secrets,
        reported: std::sync::atomic::AtomicBool::new(false),
    });
    let mut finish = Finish {
        state: state.clone(),
        started: Instant::now(),
        done: false,
    };
    let response = CURRENT.scope(state.clone(), serve(req)).await;
    let status = response.status();
    let request_id = response
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    CURRENT.sync_scope(state.clone(), || {
        finish.finish(status.as_u16(), request_id);
        if status.is_server_error() && !state.reported.load(Ordering::Relaxed) {
            let error = state.record().error.clone();
            if let Some(error) = error {
                let context = request_context().unwrap_or_default();
                observe.reporter.report_unhandled(&error, context);
            }
        }
    });
    let explained =
        status.is_server_error() || response.extensions().get::<RefusedBody>().is_some();
    if observe.debug_page && explained {
        return debug_page::render(&state, wants_json, response).await;
    }
    response
}

/// Marks a `400`-class response whose body does not say why the request's body
/// was refused. In development the reason is added, as for a server error.
#[derive(Clone, Copy)]
pub struct RefusedBody;

/// The request's path and query, safe to log.
pub fn masked_uri<B>(req: &axum::http::Request<B>) -> String {
    filter::uri_parts(req.uri(), req.extensions())
}

/// Records which route a request took and what it sent, inside the route's
/// [`RouteInfo`], which it puts in the request's extensions before any
/// extractor runs. A redirect runs no action and has none.
pub fn instrument<S>(method: MethodRouter<S>, info: Option<RouteInfo>) -> MethodRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    method.layer(Steps::one(Action(info)))
}

struct Action(Option<RouteInfo>);

impl Step for Action {
    fn call<'a>(&'a self, mut req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        if let Some(info) = &self.0 {
            req.extensions_mut().insert(info.clone());
        }
        Box::pin(process_action(self.0.as_ref(), req, next))
    }
}

async fn process_action(info: Option<&RouteInfo>, mut req: Request, next: Next<'_>) -> Response {
    let path = masked_uri(&req);
    let span = tracing::info_span!(
        target: "loco_rs::span",
        "process_action.controller",
        otel.kind = "server",
        controller = info.map(RouteInfo::controller),
        action = info.map(RouteInfo::action),
        http.request.method = %req.method(),
        url.path = path.split('?').next(),
        http.response.status_code = tracing::field::Empty,
    );
    let _ = CURRENT.try_with(|state| state.record().path = path);
    let state = CURRENT.try_with(Clone::clone).ok();
    if let Some(state) = &state {
        state.secrets.keep_path(&mut req).await;
    }
    let mut read = false;
    if is_collecting() {
        match record_request(req, info).await {
            Ok(recorded) => (req, read) = recorded,
            Err(response) => return response,
        }
    } else if let Some(info) = info {
        let _ = CURRENT.try_with(|state| {
            let mut record = state.record();
            record.controller = Some(info.controller().into());
            record.action = Some(info.action().into());
        });
    }
    if !read && let Some(state) = &state {
        req = secrets::keep_body(req, state);
    }
    let run = next.run(req).instrument(span.clone());
    #[cfg(loco_db)]
    let response = match info {
        Some(info) => sql::tagged(sql::Tagged::Route(info.clone()), run).await,
        None => run.await,
    };
    #[cfg(not(loco_db))]
    let response = run.await;
    span.record("http.response.status_code", response.status().as_u16());
    response
}

/// Put the route, client and parameters in the request's record. Also returns
/// whether the body was read (and put back).
async fn record_request(
    mut req: Request,
    info: Option<&RouteInfo>,
) -> Result<(Request, bool), Response> {
    let mut params = Map::new();
    if let Ok(path) = req.extract_parts::<RawPathParams>().await {
        for (name, value) in &path {
            params.insert(name.to_string(), Value::String(value.to_string()));
        }
    }
    let ip = match req.extract_parts::<RemoteIP>().await {
        Ok(RemoteIP::Forwarded(ip) | RemoteIP::Socket(ip)) => Some(ip.to_string()),
        _ => None,
    };
    if let Some(query) = req.uri().query() {
        add_pairs(&mut params, query.as_bytes());
    }
    let (req, read) = body_params(req, &mut params).await?;
    let request_id = req
        .extensions()
        .get::<LocoRequestId>()
        .map(|id| id.get().to_string());
    let params = (!params.is_empty()).then_some(Value::Object(params));
    collecting(|record| {
        if let Some(info) = info {
            record.controller = Some(info.controller().into());
            record.action = Some(info.action().into());
        }
        if ip.is_some() {
            record.remote_ip = ip;
        }
        record.request_id = request_id;
        record.format = request_format(&req).into();
        if let Some(params) = params {
            record.params = Some(filter::filtered(params));
        }
    });
    Ok((req, read))
}

fn add_pairs(params: &mut Map<String, Value>, encoded: &[u8]) {
    for (name, value) in url::form_urlencoded::parse(encoded) {
        params.insert(name.into_owned(), Value::String(value.into_owned()));
    }
}

/// Read a small JSON or form body into `params` and put it back. `false` for
/// a body left alone.
async fn body_params(
    req: Request,
    params: &mut Map<String, Value>,
) -> Result<(Request, bool), Response> {
    let content_type = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let mime = content_type.split(';').next().unwrap_or_default().trim();
    let json = mime == "application/json" || mime.ends_with("+json");
    let form = mime == "application/x-www-form-urlencoded";
    let small = req
        .body()
        .size_hint()
        .exact()
        .is_some_and(|size| size > 0 && size <= MAX_PARAMS_BODY);
    if !(json || form) || !small || req.method() == Method::GET {
        return Ok((req, false));
    }
    let (parts, body) = req.into_parts();
    let bytes = axum::body::to_bytes(body, usize::try_from(MAX_PARAMS_BODY).unwrap_or(usize::MAX))
        .await
        .map_err(|err| crate::Error::BadRequest(err.to_string()).into_response())?;
    let _ = CURRENT.try_with(|state| state.secrets.keep_read(&parts.headers, &bytes));
    if form {
        add_pairs(params, &bytes);
    } else if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
        match value {
            Value::Object(fields) => params.extend(fields),
            other => {
                params.insert("_json".to_string(), other);
            }
        }
    }
    Ok((Request::from_parts(parts, Body::from(bytes)), true))
}

/// Rails' "as HTML" / "as JSON" / "as */*".
fn request_format(req: &Request) -> &'static str {
    let json_path = req
        .uri()
        .path()
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("json"));
    if json_path || matches!(req.extensions().get::<RespondTo>(), Some(RespondTo::Json)) {
        return "JSON";
    }
    let headers: &HeaderMap = req.headers();
    let header = |name| {
        headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    };
    let accept = header(header::ACCEPT);
    if accept.contains("text/html") {
        "HTML"
    } else if accept.contains("json") || header(header::CONTENT_TYPE).contains("json") {
        "JSON"
    } else {
        "*/*"
    }
}
