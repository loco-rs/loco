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
mod long_body;
mod record;
pub mod scrub;
mod secrets;
#[cfg(loco_db)]
pub mod sql;
#[cfg(all(test, feature = "testing", loco_db))]
mod tests;

use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    convert::Infallible,
    future::Future,
    panic::Location,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, Once,
    },
    time::Instant,
};

use axum::{
    body::{Body, HttpBody as _},
    extract::{FromRequestParts as _, MatchedPath, RawPathParams, Request},
    http::{header, request::Parts, Extensions, HeaderMap, Method, Uri},
    response::{IntoResponse, Response},
    routing::{MethodRouter, Route},
};
use serde::Serialize;
use serde_json::{Map, Value};
use tower::{layer::layer_fn, service_fn, ServiceExt as _};
use tracing::Instrument as _;

use record::Millis;
pub use record::RequestRecord;
#[cfg(loco_db)]
pub use record::SqlEntry;
pub(crate) use record::FIELDS as RECORD_FIELDS;

use crate::{
    config::Config,
    controller::{
        middleware::{
            format::RespondTo, method_override::Overridden, remote_ip::RemoteIP,
            request_id::LocoRequestId,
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
/// The queued jobs named in one request's record; more are only counted.
const MAX_JOBS: usize = 200;
/// The largest request body read to log its parameters.
const MAX_PARAMS_BODY: u64 = 64 * 1024;

/// One request (or nothing, outside a request).
struct State {
    /// Whether SQL, jobs and parameters are recorded, or only the error.
    collect: bool,
    /// Whether every log gets the request's line.
    in_every_log: bool,
    /// Whether the text of its statements is recorded, or only their count
    /// and time.
    statements: bool,
    /// The address of the client's socket.
    socket: Option<std::net::IpAddr>,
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

/// Who reads about the error a request is answered with, so that no more is
/// written than is read.
#[derive(Clone, Copy)]
pub struct Readers {
    /// The error is an event of its own: some log has no line for the request.
    pub event: bool,
    /// The request's record gets the message.
    pub message: bool,
    /// The request's line has the details and causes too.
    pub details: bool,
}

/// The readers of an error answered with a `5xx`, or else with a `4xx`. As in
/// Rails, the request's line says why, once. The details of a `4xx` may show
/// what the client sent, so they are only where statements are.
pub fn readers_of_an_error(server_error: bool) -> Readers {
    let written = is_line_wanted(server_error);
    CURRENT
        .try_with(|state| {
            let by_line = written && state.collect && state.in_every_log;
            Readers {
                event: !by_line,
                // The error reporter reads that of a `5xx`.
                message: state.collect || server_error,
                details: by_line && (server_error || state.statements),
            }
        })
        .unwrap_or(Readers {
            event: true,
            message: false,
            details: false,
        })
}

/// Whether the request log has the text of statements: in development, in
/// tests, and where a structured log is at debug level. Elsewhere it has their
/// count and time, as in Rails.
fn wants_statements(config: &Config, environment: &Environment) -> bool {
    let logger = &config.logger;
    let debug = |enabled: bool, format: &Format, level| {
        enabled
            && matches!(format, Format::Rails | Format::Json)
            && crate::logger::logs_statements(logger.override_filter.as_deref(), level)
    };
    matches!(environment, Environment::Development | Environment::Test)
        || debug(logger.enable, &logger.format, &logger.level)
        || logger
            .file_appender
            .as_ref()
            .is_some_and(|file| debug(file.enable, &file.format, &file.level))
}

/// What is recorded of a request's statements.
#[cfg(loco_db)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Recording {
    Count,
    Text,
}

/// `None` when no request is being recorded.
#[cfg(loco_db)]
fn recording() -> Option<Recording> {
    CURRENT
        .try_with(|state| {
            state.collect.then_some(if state.statements {
                Recording::Text
            } else {
                Recording::Count
            })
        })
        .ok()
        .flatten()
}

#[cfg(loco_db)]
fn count_sql(ms: Millis) {
    collecting(|record| {
        record.queries += 1;
        record.db_ms += ms;
    });
}

#[cfg(loco_db)]
fn sql_failed(sql: &str) {
    collecting(|record| record.error_sql = Some(sql.to_string()));
}

#[cfg(loco_db)]
fn add_sql(entry: SqlEntry) {
    count_sql(entry.ms);
    collecting(|record| {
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
        collecting(|record| {
            if record.jobs.len() < MAX_JOBS {
                record.jobs.push(description);
            } else {
                record.jobs_left_out += 1;
            }
        });
    }
}

/// The current request delivered mail.
#[cfg(feature = "mailer")]
pub fn mail_delivered(subject: &str, started: Instant) {
    collecting(|record| {
        record.mails.push(format!(
            "Delivered mail: {subject} ({:.1}ms)",
            Millis::since(started).as_f64()
        ));
    });
}

/// Count `started.elapsed()` as time spent rendering views.
pub fn view_rendered(started: Instant) {
    collecting(|record| *record.views_ms.get_or_insert_default() += Millis::since(started));
}

/// Remember where the error being raised comes from.
pub fn error_raised(at: &'static Location<'static>) {
    // An absolute path is a dependency or the standard library (`map_err(Into::into)`
    // reports a line of `core`), not the app.
    if std::path::Path::new(at.file()).is_absolute() {
        return;
    }
    let _ = CURRENT.try_with(|state| {
        let mut record = state.record();
        record.error_source = None;
        record.raised = Some(at);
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

/// The current request panicked, and has been answered: its line has the
/// message where no event has it.
pub fn panicked(message: &str) {
    if readers_of_an_error(true).details {
        let _ = CURRENT.try_with(|state| {
            let mut record = state.record();
            // In development the panic hook left it as the error.
            let told = record
                .error
                .as_deref()
                .is_some_and(|error| error.starts_with("panic: "));
            record.error_details = (!told).then(|| format!("panic: {message}"));
        });
    }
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
pub fn request_identified(id: &Arc<str>) {
    let _ = CURRENT.try_with(|state| state.record().request_id = Some(id.clone()));
}

/// The id of the request being served.
pub fn served_request_id() -> Option<String> {
    CURRENT
        .try_with(|state| state.record().request_id.as_deref().map(str::to_string))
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

/// What the outermost layer needs to observe requests.
#[derive(Clone)]
pub struct Observe {
    pub(crate) collect: bool,
    in_every_log: bool,
    statements: bool,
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
            statements: wants_statements(config, environment),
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
    fn finish(&mut self, status: u16, response: &HeaderMap) {
        self.done = true;
        let enabled = self.state.collect && is_line_wanted(status >= 500);
        let mut record = self.state.record();
        record.status = status;
        record.duration_ms = Millis::since(self.started);
        if record.request_id.is_none() {
            record.request_id = response
                .get("x-request-id")
                .and_then(|id| id.to_str().ok())
                .map(Into::into);
        }
        if !self.state.collect {
            return;
        }
        record.timestamp = record::Stamp::now();
        record.event = "request".into();
        record.level = if status >= 500 { "ERROR" } else { "INFO" }.into();
        if record.remote_ip.is_none() {
            record.remote_ip = self.state.socket;
        }
        if let Some(at) = record.raised
            && record.error_source.is_none()
            && (status >= 500 || (status >= 400 && self.state.statements))
        {
            record.error_source = Some(format!("{}:{}", at.file(), at.line()));
        }
        if status < 500 {
            record.error_sql = None;
        }
        if !enabled {
            return;
        }
        let mut line = LINE.try_with(Cell::take).unwrap_or_default();
        line.clear();
        let written = record.write(&mut line);
        // A line that hides nothing has the texts of the record, so the block
        // needs no reading of the line.
        let block = (matches!(written, Ok(false)) && BLOCKS.load(Ordering::Relaxed))
            .then(|| record.block());
        // A layer may ask for the record while it writes the event.
        drop(record);
        if written.is_ok()
            && let Ok(line) = std::str::from_utf8(&line)
        {
            let _ = BLOCK.try_with(|kept| kept.replace(block));
            emit(status, line);
            let _ = BLOCK.try_with(RefCell::take);
        }
        if line.capacity() <= MAX_LINE_KEPT {
            let _ = LINE.try_with(|kept| kept.set(line));
        }
    }
}

thread_local! {
    /// The room of the last line this thread wrote.
    static LINE: Cell<Vec<u8>> = const { Cell::new(Vec::new()) };
}

/// Whether a console shows requests as blocks: known from its first one on.
static BLOCKS: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The block of the line being written, if the line hides nothing.
    static BLOCK: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// `write` on the block of the request whose `line` is being written; `own` if
/// Loco is writing it. Two consoles may each ask for it.
fn with_block<T>(line: &str, own: bool, write: impl FnOnce(&str) -> T) -> T {
    BLOCKS.store(true, Ordering::Relaxed);
    let made = own
        .then(|| BLOCK.try_with(RefCell::take).ok().flatten())
        .flatten();
    let block = made.or_else(|| {
        serde_json::from_str::<RequestRecord>(line)
            .ok()
            .map(|record| record.block())
    });
    let written = write(block.as_deref().unwrap_or(line));
    if own {
        let _ = BLOCK.try_with(|kept| kept.replace(block));
    }
    written
}

/// The most room kept for the next line.
const MAX_LINE_KEPT: usize = 16 * 1024;

impl Drop for Finish {
    fn drop(&mut self) {
        if !self.done {
            // nginx's "client closed request"
            self.finish(499, &HeaderMap::new());
        }
    }
}

/// Whether `event` is the one [`emit`] writes: its record holds no secret. An
/// app's own event may have the same target, not the same module.
pub fn is_record(event: &tracing::Metadata<'_>) -> bool {
    event.target() == REQUEST_TARGET && event.module_path() == Some(module_path!())
}

/// `method` as the log shows it.
fn method_name(method: &Method) -> Cow<'static, str> {
    match *method {
        Method::GET => "GET".into(),
        Method::POST => "POST".into(),
        Method::PUT => "PUT".into(),
        Method::PATCH => "PATCH".into(),
        Method::DELETE => "DELETE".into(),
        Method::HEAD => "HEAD".into(),
        Method::OPTIONS => "OPTIONS".into(),
        _ => method.to_string().into(),
    }
}

/// Whether a log takes the event [`emit`] writes, an error for a `5xx`.
fn is_line_wanted(server_error: bool) -> bool {
    if server_error {
        tracing::enabled!(target: "loco_rs::request", tracing::Level::ERROR)
    } else {
        tracing::enabled!(target: "loco_rs::request", tracing::Level::INFO)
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
        method: method_name(req.method()),
        path: masked_uri(&req).into_owned(),
        format: request_format(req.headers(), req.uri(), req.extensions()).into(),
        ..RequestRecord::default()
    };
    let secrets = secrets::Secrets::new(&req);
    let state = Arc::new(State {
        collect,
        in_every_log: observe.in_every_log,
        statements: observe.statements,
        socket: req
            .extensions()
            .get::<axum::extract::ConnectInfo<std::net::SocketAddr>>()
            .map(|info| info.0.ip()),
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
    CURRENT.sync_scope(state.clone(), || {
        finish.finish(status.as_u16(), response.headers());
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
pub fn masked_uri<B>(req: &axum::http::Request<B>) -> Cow<'_, str> {
    filter::uri_parts(req.uri(), req.extensions())
}

/// Records which route a request took and what it sent, inside the route's
/// [`RouteInfo`], which it puts in the request's extensions before any
/// extractor runs. A redirect runs no action and has none.
///
/// `siblings` are the handlers of the route's path. A form that named another
/// method than the one it was routed by goes to them.
pub fn instrument<S>(
    method: MethodRouter<S>,
    info: Option<RouteInfo>,
    siblings: Option<MethodRouter>,
) -> MethodRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    let action = Arc::new(Action { info, siblings });
    // Its future goes as it is into the box axum makes for a route's.
    method.layer(layer_fn(move |route: Route| {
        let action = Arc::new((action.clone(), route));
        service_fn(move |req: Request| {
            let action = action.clone();
            async move {
                let (action, route) = &*action;
                Ok::<_, Infallible>(action.call(req, route).await)
            }
        })
    }))
}

struct Action {
    info: Option<RouteInfo>,
    siblings: Option<MethodRouter>,
}

impl Action {
    async fn call(&self, mut req: Request, route: &Route) -> Response {
        if let Some(siblings) = &self.siblings
            && req.extensions_mut().remove::<Overridden>().is_some()
        {
            return answered(Box::pin(siblings.clone().oneshot(req)).await);
        }
        if let Some(info) = &self.info {
            req.extensions_mut().insert(info.clone());
        }
        process_action(self.info.as_ref(), req, route).await
    }
}

fn answered(response: std::result::Result<Response, Infallible>) -> Response {
    match response {
        Ok(response) => response,
        Err(never) => match never {},
    }
}

async fn process_action(info: Option<&RouteInfo>, req: Request, route: &Route) -> Response {
    let (mut parts, mut body) = req.into_parts();
    let path = filter::uri_parts(&parts.uri, &parts.extensions);
    let span = tracing::info_span!(
        target: "loco_rs::span",
        "process_action.controller",
        otel.kind = "server",
        controller = info.map(RouteInfo::controller),
        action = info.map(RouteInfo::action),
        http.request.method = %parts.method,
        url.path = path.split('?').next(),
        http.response.status_code = tracing::field::Empty,
    );
    let state = CURRENT.try_with(Clone::clone).ok();
    if let Some(state) = &state {
        {
            let mut record = state.record();
            if record.path != path {
                record.path = path.into_owned();
            }
            if let Some(info) = info {
                record.controller = Some(info.controller().into());
                record.action = Some(info.action().into());
            }
        }
        // Without a route there is no pattern to rule parameters out by.
        let pattern = parts.extensions.get::<MatchedPath>();
        let has_params = pattern.is_none_or(|pattern| pattern.as_str().contains('{'));
        let params = if has_params
            && (state.collect || pattern.is_none_or(|p| filter::has_filtered_param(p.as_str())))
        {
            RawPathParams::from_request_parts(&mut parts, &())
                .await
                .ok()
        } else {
            None
        };
        if let Some(params) = &params {
            state.secrets.keep_path(params);
        }
        let read = if state.collect {
            match record_request(state, &mut parts, body, params).await {
                Ok(recorded) => recorded,
                Err(response) => return response,
            }
        } else {
            (body, false)
        };
        body = if read.1 {
            read.0
        } else {
            secrets::keep_body(&parts.headers, read.0, state)
        };
    }
    let req = Request::from_parts(parts, body);
    let run = route.clone().oneshot(req);
    let run = async {
        // Off by default: only an exporter reads it.
        answered(if span.is_disabled() {
            run.await
        } else {
            run.instrument(span.clone()).await
        })
    };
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

/// Put the client and parameters in the request's record. Also returns whether
/// the body was read (and put back).
async fn record_request(
    state: &State,
    parts: &mut Parts,
    body: Body,
    path: Option<RawPathParams>,
) -> Result<(Body, bool), Response> {
    let mut params = Map::new();
    if let Some(path) = path {
        for (name, value) in &path {
            params.insert(name.to_string(), Value::String(value.to_string()));
        }
    }
    let ip = match RemoteIP::from_request_parts(parts, &()).await {
        Ok(RemoteIP::Forwarded(ip) | RemoteIP::Socket(ip)) => Some(ip),
        _ => None,
    };
    if let Some(query) = parts.uri.query() {
        add_pairs(&mut params, query.as_bytes());
    }
    let (body, read) = body_params(state, parts, body, &mut params).await?;
    let params = (!params.is_empty()).then(|| {
        let mut params = Value::Object(params);
        let mut hidden = Vec::new();
        filter::mask(&mut params, &mut |value| {
            scrub::collect(value, true, &mut hidden);
        });
        // What was not read here keeps its own values.
        if read {
            state.secrets.keep(hidden);
        }
        params
    });
    let mut record = state.record();
    if ip.is_some() {
        record.remote_ip = ip;
    }
    let id = parts.extensions.get::<LocoRequestId>();
    if let Some(id) = id
        && record.request_id.as_deref() != Some(id.get())
    {
        record.request_id = Some(id.get().into());
    }
    record.format = request_format(&parts.headers, &parts.uri, &parts.extensions).into();
    if params.is_some() {
        record.params = params;
    }
    drop(record);
    Ok((body, read))
}

fn add_pairs(params: &mut Map<String, Value>, encoded: &[u8]) {
    for (name, value) in url::form_urlencoded::parse(encoded) {
        params.insert(name.into_owned(), Value::String(value.into_owned()));
    }
}

/// Read a small JSON or form body into `params` and put it back. `false` for
/// a body left alone.
async fn body_params(
    state: &State,
    parts: &Parts,
    body: Body,
    params: &mut Map<String, Value>,
) -> Result<(Body, bool), Response> {
    let content_type = parts
        .headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let mime = content_type.split(';').next().unwrap_or_default().trim();
    let json = mime == "application/json" || mime.ends_with("+json");
    let form = mime == "application/x-www-form-urlencoded";
    let small = body
        .size_hint()
        .exact()
        .is_some_and(|size| size > 0 && size <= MAX_PARAMS_BODY);
    if !(json || form) || !small || parts.method == Method::GET {
        return Ok((body, false));
    }
    let bytes = axum::body::to_bytes(body, usize::try_from(MAX_PARAMS_BODY).unwrap_or(usize::MAX))
        .await
        .map_err(|err| crate::Error::BadRequest(err.to_string()).into_response())?;
    if form {
        state.secrets.keep_form(&bytes);
        add_pairs(params, &bytes);
    } else {
        let read = serde_json::from_slice::<secrets::Params>(&bytes);
        if !matches!(&read, Ok(read) if !read.repeated) {
            state.secrets.keep_json(&bytes);
        }
        match read.map(|read| read.value) {
            Ok(Value::Object(fields)) => params.extend(fields),
            Ok(other) => {
                params.insert("_json".to_string(), other);
            }
            Err(_) => {}
        }
    }
    Ok((Body::from(bytes), true))
}

/// Rails' "as HTML" / "as JSON" / "as */*".
fn request_format(headers: &HeaderMap, uri: &Uri, extensions: &Extensions) -> &'static str {
    let json_path = uri
        .path()
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("json"));
    if json_path || matches!(extensions.get::<RespondTo>(), Some(RespondTo::Json)) {
        return "JSON";
    }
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
