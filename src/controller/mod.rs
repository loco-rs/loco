//! Manage web server routing
//!
//! # Example
//!
//! An app draws its routes in [`Hooks::routes`](crate::app::Hooks::routes),
//! on a [`RouteSet`]:
//!
//! ```rust
//! use loco_rs::{
//!    app::Hooks,
//!    prelude::*,
//!    task::Tasks,
//! };
//!
//! async fn health() -> Result<Response> {
//!     format::empty()
//! }
//!
//! pub struct App;
//!
//! impl Hooks for App {
//!     fn app_name() -> &'static str {
//!         env!("CARGO_CRATE_NAME")
//!     }
//!
//!     fn routes(routes: &mut RouteSet) {
//!         routes.get("/up", health);
//!     }
//!
//!     fn tasks(tasks: &mut Tasks) {}
//!
//!     fn migrations() -> loco_rs::orm::migrate::Migrations {
//!         loco_rs::orm::migrate::Migrations::new()
//!     }
//! }
//! ```

use axum::{
    extract::FromRequest,
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use colored::Colorize;
pub(crate) use request_scope::scope_requests;
pub use route_info::RouteInfo;
pub use routing::{
    path, Constraint, Endpoint, Extras, HandlerTarget, IntoResources, LayerFn, MountTarget,
    PathArgs, PathNames, PathParams, Pattern, RedirectTarget, Resources, Route, RouteCheck,
    RouteSet, RouteTable, Segment, Verbs,
};
use serde::Serialize;

#[cfg(loco_db)]
use crate::model::ModelError;
use crate::{config::ValidationResponse, errors::Error, instrumentation::scrub, Result};

mod backtrace;
pub(crate) mod blocking;
pub mod extractor;
#[cfg(loco_db)]
pub mod form;
pub mod format;
pub mod inertia;
pub mod jobs_dashboard;
pub mod middleware;
pub mod monitoring;
pub mod rate_limit;
pub(crate) mod request_scope;
pub(crate) mod route_info;
pub mod routing;
pub(crate) mod scope;
pub(crate) mod scoped_body;
pub mod turbo;
pub mod views;

/// Create an unauthorized error with a specified message.
///
/// This function is used to generate an `Error::Unauthorized` variant with a
/// custom message.
///
/// # Errors
///
/// returns unauthorized enum
///
/// # Example
///
/// ```rust
/// use loco_rs::prelude::*;
///
/// async fn login() -> Result<Response> {
///     let valid = false;
///     if !valid {
///         return unauthorized("unauthorized access");
///     }
///     format::json(())
/// }
/// ````
pub fn unauthorized<T: Into<String>, U>(msg: T) -> Result<U> {
    Err(Error::Unauthorized(msg.into()))
}

/// Return a bad request with a message
///
/// # Errors
///
/// This function will return an error result
pub fn bad_request<T: Into<String>, U>(msg: T) -> Result<U> {
    Err(Error::BadRequest(msg.into()))
}

/// return not found status code
///
/// # Errors
/// Currently this function doesn't return any error. this is for feature
/// functionality
pub fn not_found<T>() -> Result<T> {
    Err(Error::NotFound)
}
#[derive(Clone, Debug, Serialize)]
/// Structure representing details about an error.
pub struct ErrorDetail {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Boxed so `ErrorDetail` (and so `loco_rs::Error`) stays small; the JSON
    /// shape is unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Box<serde_json::Value>>,
}

impl ErrorDetail {
    /// Create a new `ErrorDetail` with the specified error and description.
    #[must_use]
    pub fn new<T1: Into<String> + AsRef<str>, T2: Into<String> + AsRef<str>>(
        error: T1,
        description: T2,
    ) -> Self {
        let description = (!description.as_ref().is_empty()).then(|| description.into());
        Self {
            error: Some(error.into()),
            description,
            errors: None,
        }
    }

    /// Create an `ErrorDetail` with only an error reason and no description.
    #[must_use]
    pub fn with_reason<T: Into<String>>(error: T) -> Self {
        Self {
            error: Some(error.into()),
            description: None,
            errors: None,
        }
    }
}

/// What an error response is, attached to it as a response extension by
/// `IntoResponse for Error`.
///
/// The body stays JSON; this lets middleware see that a response is an error
/// and answer it differently without parsing the body. The
/// [`error_pages`](middleware::error_pages) middleware reads it to render
/// `views/errors/<status>.html` for a browser; an app's own middleware can
/// read it the same way:
///
/// ```rust
/// use loco_rs::controller::ErrorInfo;
/// # fn f(res: &axum::response::Response) {
/// if let Some(info) = res.extensions().get::<ErrorInfo>() {
///     tracing::info!(code = %info.code, "answered with an error");
/// }
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ErrorInfo {
    /// The response status.
    pub status: StatusCode,
    /// The `"error"` field of the body (`"not_found"`, `"conflict"`, ...),
    /// or the canonical code of the status when the body has none.
    pub code: String,
    /// The `"description"` field of the body, if any.
    pub description: Option<String>,
}

impl ErrorInfo {
    /// The info for a bare status with no body to describe it, such as the
    /// router's own empty `404`/`405`.
    #[must_use]
    pub fn from_status(status: StatusCode) -> Self {
        Self {
            status,
            code: crate::errors::canonical_code(status).to_string(),
            description: None,
        }
    }

    fn from_detail(status: StatusCode, detail: ErrorDetail) -> Self {
        Self {
            status,
            code: detail
                .error
                .unwrap_or_else(|| crate::errors::canonical_code(status).to_string()),
            description: detail.description,
        }
    }
}

#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(Error))]
pub struct Json<T>(pub T);

impl<T: std::fmt::Debug> std::fmt::Debug for Json<T> {
    /// `Json(..)`, without the values of the names in `logger.filter_parameters`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::logger::filter::debug_wrapper(f, "Json", &self.0)
    }
}

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> axum::response::Response {
        format::json(self.0).into_response()
    }
}

/// Build the `(StatusCode, ErrorDetail)` pair for a validation error, shared
/// by [`Error::Validation`] and <code>[Error::Model]([ModelError::Validation])</code>
/// so both report the same shape.
///
/// The shape follows `errors.validation_response` of the app serving the
/// request (see [`crate::config::ValidationResponse`]); outside a request it
/// is the default `422` one.
fn validation_error_response(
    errors: &crate::validation::ModelValidationErrors,
) -> (StatusCode, ErrorDetail) {
    match scope::validation_response() {
        ValidationResponse::Legacy => (
            StatusCode::BAD_REQUEST,
            ErrorDetail {
                error: None,
                description: None,
                errors: Some(Box::new(
                    serde_json::to_value(without_secrets(errors)).unwrap_or_default(),
                )),
            },
        ),
        ValidationResponse::UnprocessableEntity => (
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorDetail {
                error: Some("unprocessable_entity".to_string()),
                description: Some("Validation failed".to_string()),
                errors: Some(Box::new(
                    serde_json::to_value(errors.messages()).unwrap_or_default(),
                )),
            },
        ),
    }
}

/// The failures by field for the `400` body, whose `params` hold what was sent:
/// not for the names in `logger.filter_parameters`, nor for two fields that had to match, as the
/// other one may be a password.
fn without_secrets(
    errors: &crate::validation::ModelValidationErrors,
) -> std::collections::BTreeMap<String, Vec<crate::validation::ValidationError>> {
    let mut fields = errors.errors.clone();
    crate::logger::filter::with_current(|filter| {
        for (name, failures) in &mut fields {
            let last = name.rsplit('.').next().unwrap_or(name);
            let secret = filter.matches(name) || filter.matches(last);
            for failure in failures {
                if secret || failure.code == "must_match" {
                    for sent in ["value", "other"] {
                        if let Some(value) = failure.params.get_mut(sent) {
                            *value = "[FILTERED]".into();
                        }
                    }
                }
            }
        }
    });
    fields
}

/// The body of a `422` for loco-orm's validation errors: an [`ErrorDetail`] whose `errors`
/// are not copied into a JSON value first.
#[cfg(loco_db)]
#[derive(Serialize)]
struct RefusedWrite<'a> {
    error: Option<&'a str>,
    description: Option<&'a str>,
    errors: crate::validation::Messages<'a>,
}

/// The response for a loco-orm error: the rows the caller asked for that
/// are not there are `404`, a unique violation or a stale write `409`, a refused
/// write or a failed validation `422` (validation follows `errors.validation_response`,
/// like every other validation failure), a value the database cannot store (such as a NUL
/// in text on PostgreSQL) `400`, a full password queue `503` with `Retry-After`, and anything
/// else a generic `500`: a value too long for its column too, as in Rails, for the app lacks a
/// validation then. Validation errors the body has yet to list are left in `refused`.
#[cfg(loco_db)]
fn orm_error_response<'a>(
    err: &'a loco_orm::Error,
    refused: &mut Option<&'a loco_orm::error::ValidationErrors>,
) -> (StatusCode, ErrorDetail) {
    use loco_orm::Error as E;
    match err {
        E::NotFound { .. } => (
            StatusCode::NOT_FOUND,
            ErrorDetail::new("not_found", "Resource was not found"),
        ),
        E::Validation(errors) => match scope::validation_response() {
            ValidationResponse::Legacy => {
                validation_error_response(&crate::validation::ModelValidationErrors::from(errors))
            }
            ValidationResponse::UnprocessableEntity => {
                *refused = Some(errors);
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    ErrorDetail::new("unprocessable_entity", "Validation failed"),
                )
            }
        },
        E::UniqueViolation(_) => (
            StatusCode::CONFLICT,
            ErrorDetail::new("conflict", "Resource already exists"),
        ),
        E::Stale { .. } => (
            StatusCode::CONFLICT,
            ErrorDetail::new("stale", "Resource was changed by someone else"),
        ),
        E::InvalidText { .. } => (
            StatusCode::BAD_REQUEST,
            ErrorDetail::new("bad_request", "A text value holds a NUL character"),
        ),
        E::UnstorableValue { .. } => (
            StatusCode::BAD_REQUEST,
            ErrorDetail::new("bad_request", "A value cannot be stored"),
        ),
        E::Aborted { .. } => (
            StatusCode::UNPROCESSABLE_ENTITY,
            ErrorDetail::new("aborted", "The change was refused"),
        ),
        E::PasswordQueueFull { .. } => (
            StatusCode::SERVICE_UNAVAILABLE,
            ErrorDetail::new("service_unavailable", "Try again in a few seconds."),
        ),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            ErrorDetail::new("internal_server_error", "Internal Server Error"),
        ),
    }
}

/// The `Display` of every `source()` below `err`, outermost first, joined
/// with `": "`; `None` when it has no source.
fn source_chain(err: &dyn std::error::Error) -> Option<String> {
    let mut causes = Vec::new();
    let mut next = err.source();
    while let Some(cause) = next {
        causes.push(cause.to_string());
        next = cause.source();
    }
    (!causes.is_empty()).then(|| causes.join(": "))
}

/// `text` written into a string with room for a usual error.
fn written(text: std::fmt::Arguments<'_>) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(256);
    let _ = out.write_fmt(text);
    out
}

/// What the log says about an error a request is answered with.
struct Explained {
    readers: crate::instrumentation::Readers,
    message: String,
    /// The `Debug` form, which may show what the client sent. That of an
    /// `HttpError` or a wrapper holds its causes. Empty when nobody reads it.
    details: String,
    /// An app's `HttpError` usually wraps the real failure (`#[from]
    /// loco_orm::Error`); its `Display` is only the outer message, so the chain
    /// of sources is kept apart.
    causes: Option<String>,
}

impl Explained {
    /// Only what somebody reads is written: `None` when nobody does.
    fn of(err: &Error, status: StatusCode) -> Option<Self> {
        let mut readers = crate::instrumentation::readers_of_an_error(status.is_server_error());
        readers.event = readers.event && tracing::enabled!(tracing::Level::ERROR);
        if !(readers.event || readers.message) {
            return None;
        }
        let mut explained = Self {
            readers,
            message: String::new(),
            details: String::new(),
            causes: None,
        };
        let whole = readers.event || readers.details;
        match err {
            Error::Http(inner) => {
                explained.message = written(format_args!("{inner}"));
                if whole {
                    explained.details = written(format_args!("{inner:?}"));
                    explained.causes = source_chain(inner.as_ref());
                }
            }
            err => {
                explained.message = written(format_args!("{err}"));
                if whole {
                    explained.details = written(format_args!("{err:?}"));
                }
            }
        }
        explained.message = scrub::owned(explained.message);
        explained.details = scrub::owned(explained.details);
        explained.causes = explained.causes.map(scrub::owned);
        Some(explained)
    }

    /// Tells the readers.
    fn tell(self) {
        if self.readers.event {
            self.log();
        }
        if self.readers.message {
            crate::instrumentation::error_answered(
                self.message,
                self.readers.details.then_some((self.details, self.causes)),
            );
        }
    }

    fn log(&self) {
        tracing::error!(
            error.msg = self.message,
            error.details = self.details,
            error.causes = self.causes.as_deref(),
            "controller_error"
        );
    }
}

/// What the client is told of a request whose body was refused. Why is not in
/// it: that can hold what was sent. The log has it, and the answer in
/// development.
fn refused_body_detail(status: StatusCode) -> ErrorDetail {
    let description = match status {
        StatusCode::PAYLOAD_TOO_LARGE => "The request body is too large",
        StatusCode::UNSUPPORTED_MEDIA_TYPE => "The content type of the request is not supported",
        StatusCode::UNPROCESSABLE_ENTITY => "The request body does not have the expected content",
        _ => return ErrorDetail::with_reason("Bad Request"),
    };
    ErrorDetail::new(crate::errors::canonical_code(status), description)
}

/// What the client is told of a query string that was refused.
pub(crate) const QUERY_REFUSED: &str = "The query string is not valid";

/// How the plain text starts that axum's own extractors (`Query`, `Path`,
/// `Form`, its `Json`, ..) answer a request with that they refuse, and what the
/// client is told instead when that is not [`refused_body_detail`]. Nothing else marks such
/// an answer.
const REFUSALS: [(&str, Option<&str>); 10] = [
    ("Failed to deserialize query string", Some(QUERY_REFUSED)),
    ("Invalid URL: ", Some("The path is not valid")),
    ("Failed to deserialize form", None),
    ("Form requests must have ", None),
    ("Failed to deserialize the JSON body", None),
    ("Failed to parse the request body as JSON", None),
    ("Expected request with `Content-Type: ", None),
    ("Failed to buffer the request body", None),
    ("Request body didn't contain valid UTF-8", None),
    ("Invalid `boundary` for ", None),
];

/// A longer text is not looked at: it is no refusal.
const LONGEST_REFUSAL: usize = 64 * 1024;

/// Whether an extractor of axum may have given `response`.
pub(crate) fn may_be_of_an_extractor(response: &Response) -> bool {
    matches!(response.status().as_u16(), 400 | 413 | 415 | 422)
        && response.extensions().get::<ErrorInfo>().is_none()
        && response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|kind| kind == "text/plain; charset=utf-8")
        && axum::body::HttpBody::size_hint(response.body())
            .exact()
            .is_some_and(|size| size <= LONGEST_REFUSAL as u64)
}

/// `response`, in the usual shape of an error when an extractor of axum gave it.
pub(crate) async fn answer_of_an_extractor(response: Response) -> Response {
    let status = response.status();
    let (parts, body) = response.into_parts();
    let Ok(text) = axum::body::to_bytes(body, LONGEST_REFUSAL).await else {
        return (status, Json(refused_body_detail(status))).into_response();
    };
    let said = REFUSALS
        .iter()
        .find(|(start, _)| text.starts_with(start.as_bytes()));
    let Some((_, description)) = said else {
        return Response::from_parts(parts, axum::body::Body::from(text));
    };
    if crate::instrumentation::readers_of_an_error(false).message {
        let reason = scrub::text(&String::from_utf8_lossy(&text));
        crate::instrumentation::error_answered(reason, None);
    }
    let mut detail = refused_body_detail(status);
    if detail.description.is_none() {
        detail.description = description.map(ToString::to_string);
    }
    let mut response = (status, Json(&detail)).into_response();
    let extensions = response.extensions_mut();
    extensions.insert(ErrorInfo::from_detail(status, detail));
    extensions.insert(crate::instrumentation::RefusedBody);
    response
}

impl IntoResponse for Error {
    /// Convert an `Error` into an HTTP response.
    #[allow(clippy::cognitive_complexity, clippy::too_many_lines)]
    fn into_response(self) -> Response {
        let error = match self {
            Self::WithBacktrace { inner, backtrace } => {
                // Not on stdout: a command (`eval 'app.get(..)'`) prints its result there.
                crate::say::say_err!("\n{}", scrub::text(&inner.to_string()).red().underline());
                let _ = backtrace::print_backtrace(&backtrace);
                // The wrapped error answers and is logged as if it had none.
                return (*inner).into_response();
            }
            error => error,
        };
        let refused_body = matches!(
            error,
            Self::JsonRejection(_) | Self::AxumFormRejection(_) | Self::AxumQueryRejection(_)
        );
        #[cfg(loco_db)]
        let busy = match &error {
            Self::Orm(e) | Self::Model(ModelError::Orm(e)) => {
                matches!(**e, loco_orm::Error::PasswordQueueFull { .. })
            }
            _ => false,
        };
        #[cfg(not(loco_db))]
        let busy = false;

        #[cfg(loco_db)]
        let mut refused = None;
        let (status, detail) = match &error {
            Self::NotFound => (
                StatusCode::NOT_FOUND,
                ErrorDetail::new("not_found", "Resource was not found"),
            ),
            Self::Unauthorized(_) => (
                StatusCode::UNAUTHORIZED,
                ErrorDetail::new(
                    "unauthorized",
                    "You do not have permission to access this resource",
                ),
            ),
            Self::CustomError(status, detail) => (*status, detail.clone()),
            Self::Http(err) => (
                err.status(),
                ErrorDetail {
                    error: Some(err.code().to_string()),
                    description: crate::errors::HttpError::description(err.as_ref()),
                    errors: None,
                },
            ),
            // Answered above.
            Self::WithBacktrace { .. } => return error.into_response(),
            Self::BadRequest(err) => (
                StatusCode::BAD_REQUEST,
                ErrorDetail::new("Bad Request", err),
            ),
            Self::JsonRejection(err) => {
                tracing::debug!(err = scrub::text(&err.body_text()), "json rejection");
                (err.status(), refused_body_detail(err.status()))
            }
            Self::AxumQueryRejection(err) => {
                tracing::debug!(err = scrub::text(&err.body_text()), "query rejection");
                (err.status(), ErrorDetail::new("Bad Request", QUERY_REFUSED))
            }
            Self::AxumFormRejection(err) => {
                tracing::debug!(err = scrub::text(&err.body_text()), "form rejection");
                (err.status(), refused_body_detail(err.status()))
            }

            Self::Multipart(err) => {
                tracing::debug!(err = scrub::text(&err.body_text()), "multipart error");
                (err.status(), refused_body_detail(err.status()))
            }

            Self::Validation(errors) => validation_error_response(errors),

            #[cfg(loco_db)]
            Self::Model(ModelError::EntityNotFound) => (
                StatusCode::NOT_FOUND,
                ErrorDetail::new("not_found", "Resource was not found"),
            ),
            #[cfg(loco_db)]
            Self::Model(ModelError::EntityAlreadyExists) => (
                StatusCode::CONFLICT,
                ErrorDetail::new("conflict", "Resource already exists"),
            ),
            #[cfg(loco_db)]
            Self::Model(ModelError::Validation(errors)) => validation_error_response(errors),

            // --- Internal / infrastructure errors: deliberately no `_` arm.
            //
            // `Error` is `#[non_exhaustive]` for downstream crates, but this
            // match lives inside `loco_rs` itself, where an exhaustive match
            // over a local enum is allowed. Keeping it exhaustive (instead of
            // a trailing wildcard) means that adding a new `Error` variant
            // anywhere in the crate is a compile error here until someone
            // deliberately decides which HTTP status it should map to, rather
            // than silently defaulting to 500. Every variant below is an
            // internal/infrastructure error, so they are all mapped to the
            // same generic 500 response.
            Self::Message(_)
            | Self::InternalServerError
            | Self::QueueProviderMissing
            | Self::TaskNotFound(_)
            | Self::NeedsConfirmation(_)
            | Self::Argument(_)
            | Self::NoConfig { .. }
            | Self::Scheduler(_)
            | Self::Axum(_)
            | Self::Tera(_)
            | Self::JSON(_)
            | Self::YAMLFile(_, _)
            | Self::YAML(_)
            | Self::MissingEnvVars { .. }
            | Self::Worker(_)
            | Self::IO(_)
            | Self::InvalidHeaderValue(_)
            | Self::InvalidHeaderName(_)
            | Self::InvalidMethod(_)
            | Self::Storage(_)
            | Self::Cache(_)
            | Self::VersionCheck(_)
            | Self::Any(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorDetail::new("internal_server_error", "Internal Server Error"),
            ),

            #[cfg(feature = "mailer")]
            Self::EmailSender(_) | Self::Smtp(_) | Self::ParseAddress(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorDetail::new("internal_server_error", "Internal Server Error"),
            ),

            #[cfg(loco_db)]
            Self::Orm(err) => orm_error_response(err, &mut refused),
            #[cfg(loco_db)]
            Self::Model(ModelError::Orm(err)) => orm_error_response(err, &mut refused),

            // Other `ModelError` variants are internal/infrastructure errors
            // (DB, generic `Any`, free-form `Message`, and, when `auth`
            // is enabled, `Jwt`) and are collapsed to 500 like their
            // top-level counterparts.
            #[cfg(loco_db)]
            Self::Model(ModelError::Any(_) | ModelError::Message(_)) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorDetail::new("internal_server_error", "Internal Server Error"),
            ),
            #[cfg(all(loco_db, feature = "auth"))]
            Self::Model(ModelError::Jwt(_)) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorDetail::new("internal_server_error", "Internal Server Error"),
            ),

            #[cfg(feature = "redis")]
            Self::Redis(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorDetail::new("internal_server_error", "Internal Server Error"),
            ),

            #[cfg(loco_db)]
            Self::Sqlx(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorDetail::new("internal_server_error", "Internal Server Error"),
            ),

            #[cfg(all(debug_assertions, feature = "cli"))]
            Self::Generators(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                ErrorDetail::new("internal_server_error", "Internal Server Error"),
            ),
        };

        if let Some(explained) = Explained::of(&error, status) {
            let event = explained.readers.event;
            explained.tell();
            if let Self::Unauthorized(err) = &error
                && event
            {
                tracing::warn!(err);
            }
        }
        #[cfg(loco_db)]
        let written = refused.map(|errors| {
            Json(RefusedWrite {
                error: detail.error.as_deref(),
                description: detail.description.as_deref(),
                errors: crate::validation::Messages(errors),
            })
            .into_response()
        });
        #[cfg(loco_db)]
        let mut response = written.unwrap_or_else(|| Json(&detail).into_response());
        #[cfg(not(loco_db))]
        let mut response = Json(&detail).into_response();
        *response.status_mut() = status;
        response
            .extensions_mut()
            .insert(ErrorInfo::from_detail(status, detail));
        if refused_body {
            response
                .extensions_mut()
                .insert(crate::instrumentation::RefusedBody);
        }
        if busy {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("5"));
        }
        response
    }
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;

    use super::*;

    #[tokio::test]
    async fn the_legacy_body_leaves_out_secrets() {
        let failure = |code: &str| crate::validation::ValidationError {
            code: code.to_string(),
            message: None,
            params: [("min", 12), ("value", 7), ("other", 7)]
                .map(|(name, value)| (name.to_string(), value.into()))
                .into(),
        };
        let errors = crate::validation::ModelValidationErrors {
            errors: [
                ("name", "length"),
                ("password", "length"),
                ("account.secret", "length"),
                ("again", "must_match"),
            ]
            .map(|(name, code)| (name.to_string(), vec![failure(code)]))
            .into(),
        };
        let scope = std::sync::Arc::new(scope::Scope {
            errors: Some(std::sync::Arc::new(crate::config::Errors {
                validation_response: ValidationResponse::Legacy,
                ..crate::config::Errors::default()
            })),
            ..scope::Scope::default()
        });
        let (status, detail) = scope
            .run(async { validation_error_response(&errors) })
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let body = detail.errors.unwrap();
        assert_eq!(body["name"][0]["params"]["value"], 7);
        for name in ["password", "account.secret", "again"] {
            let params = &body[name][0]["params"];
            assert_eq!(params["min"], 12, "{name}");
            assert_eq!(params["value"], "[FILTERED]", "{name}");
            assert_eq!(params["other"], "[FILTERED]", "{name}");
        }
    }

    /// A command prints its result on stdout, so the backtrace of an error
    /// answered in-process goes to stderr. Run in a process of its own, whose
    /// output can be read.
    #[test]
    fn a_backtrace_is_printed_on_stderr() {
        const CHILD: &str = "LOCO_TEST_PRINTS_A_BACKTRACE";
        if std::env::var_os(CHILD).is_some() {
            let err = Error::WithBacktrace {
                inner: Box::new(Error::string("it broke")),
                backtrace: Box::new(std::backtrace::Backtrace::force_capture()),
            };
            assert_eq!(
                err.into_response().status(),
                StatusCode::INTERNAL_SERVER_ERROR
            );
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture"])
            .arg("controller::tests::a_backtrace_is_printed_on_stderr")
            .env(CHILD, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{stdout}{stderr}");
        assert!(stdout.contains("1 passed"), "{stdout}");
        assert!(stderr.contains("it broke"), "{stderr}");
        assert!(!stdout.contains("it broke"), "{stdout}");
        assert!(!stdout.contains("print_backtrace"), "{stdout}");
        assert!(!stdout.contains("force_capture"), "{stdout}");
    }

    async fn response_json(err: Error) -> (StatusCode, serde_json::Value) {
        let response = err.into_response();
        let status = response.status();
        let body = to_bytes(response.into_body(), 1024 * 1024)
            .await
            .expect("failed to read response body");
        let json: serde_json::Value =
            serde_json::from_slice(&body).expect("response body is not valid JSON");
        (status, json)
    }

    #[cfg(loco_db)]
    #[tokio::test]
    async fn model_entity_not_found_maps_to_404() {
        let (status, json) = response_json(Error::Model(ModelError::EntityNotFound)).await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            json,
            serde_json::json!({
                "error": "not_found",
                "description": "Resource was not found"
            })
        );
    }

    #[cfg(loco_db)]
    #[tokio::test]
    async fn a_full_password_queue_maps_to_503_with_retry_after() {
        let full = || loco_orm::Error::PasswordQueueFull { waiting: 64 };
        for err in [
            Error::Orm(Box::new(full())),
            Error::Model(ModelError::Orm(Box::new(full()))),
        ] {
            let response = err.into_response();
            assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(response.headers()[header::RETRY_AFTER], "5");
        }
    }

    #[cfg(loco_db)]
    #[tokio::test]
    async fn model_entity_already_exists_maps_to_409() {
        let (status, json) = response_json(Error::Model(ModelError::EntityAlreadyExists)).await;

        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(
            json,
            serde_json::json!({
                "error": "conflict",
                "description": "Resource already exists"
            })
        );
    }

    #[cfg(loco_db)]
    #[tokio::test]
    async fn model_validation_maps_same_as_top_level_validation() {
        use crate::validation::{ModelValidationErrors, ValidationError};
        use std::collections::BTreeMap;

        let mut errors: BTreeMap<String, Vec<ValidationError>> = BTreeMap::new();
        errors.insert(
            "username".to_string(),
            vec![ValidationError {
                code: "length".to_string(),
                message: Some("username must be at least 3 characters".to_string()),
                params: std::collections::HashMap::new(),
            }],
        );
        let model_errors = ModelValidationErrors {
            errors: errors.clone(),
        };

        let (model_status, model_json) =
            response_json(Error::Model(ModelError::Validation(model_errors))).await;
        let (top_level_status, top_level_json) =
            response_json(Error::Validation(ModelValidationErrors { errors })).await;

        assert_eq!(model_status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(model_status, top_level_status);
        assert_eq!(model_json, top_level_json);
    }

    #[tokio::test]
    async fn axum_form_rejection_maps_to_4xx_not_500() {
        #[derive(Debug, serde::Deserialize)]
        struct Data {
            #[allow(dead_code)]
            email: String,
        }

        let request = axum::http::Request::builder()
            .method(axum::http::Method::POST)
            .uri("/")
            .header(
                axum::http::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(axum::body::Body::from(""))
            .unwrap();

        let rejection = axum::extract::Form::<Data>::from_request(request, &())
            .await
            .expect_err("expected a form rejection for a missing required field");

        let (status, json) = response_json(Error::AxumFormRejection(rejection)).await;

        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            json,
            serde_json::json!({
                "error": "unprocessable_entity",
                "description": "The request body does not have the expected content"
            })
        );
    }

    #[tokio::test]
    async fn not_found_still_maps_to_404() {
        let (status, json) = response_json(Error::NotFound).await;

        assert_eq!(status, StatusCode::NOT_FOUND);
        assert_eq!(
            json,
            serde_json::json!({
                "error": "not_found",
                "description": "Resource was not found"
            })
        );
    }

    #[tokio::test]
    async fn infra_error_maps_to_500_with_standard_body() {
        for err in [
            Error::Message("boom".to_string()),
            Error::InternalServerError,
        ] {
            let (status, json) = response_json(err).await;

            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
            assert_eq!(
                json,
                serde_json::json!({
                    "error": "internal_server_error",
                    "description": "Internal Server Error"
                })
            );
        }
    }

    #[tokio::test]
    async fn bad_request_still_maps_to_400() {
        let (status, json) = response_json(Error::BadRequest("x".to_string())).await;

        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(
            json,
            serde_json::json!({
                "error": "Bad Request",
                "description": "x"
            })
        );
    }

    /// The JSON body and status of every variant that has its own mapping,
    /// as they were before `Error::Http` and `ErrorInfo` were added. The
    /// JSON a client gets must never change with them.
    #[tokio::test]
    async fn json_error_bodies_unchanged() {
        let internal = serde_json::json!({
            "error": "internal_server_error",
            "description": "Internal Server Error"
        });
        #[allow(unused_mut)]
        let mut cases: Vec<(Error, StatusCode, serde_json::Value)> = vec![
            (
                Error::NotFound,
                StatusCode::NOT_FOUND,
                serde_json::json!({"error": "not_found", "description": "Resource was not found"}),
            ),
            (
                Error::Unauthorized("secret reason".to_string()),
                StatusCode::UNAUTHORIZED,
                serde_json::json!({
                    "error": "unauthorized",
                    "description": "You do not have permission to access this resource"
                }),
            ),
            (
                Error::BadRequest("x".to_string()),
                StatusCode::BAD_REQUEST,
                serde_json::json!({"error": "Bad Request", "description": "x"}),
            ),
            (
                Error::CustomError(StatusCode::IM_A_TEAPOT, ErrorDetail::new("teapot", "short")),
                StatusCode::IM_A_TEAPOT,
                serde_json::json!({"error": "teapot", "description": "short"}),
            ),
            (
                Error::CustomError(StatusCode::GONE, ErrorDetail::with_reason("gone")),
                StatusCode::GONE,
                serde_json::json!({"error": "gone"}),
            ),
            (
                Error::Validation(crate::validation::ModelValidationErrors {
                    errors: std::collections::BTreeMap::new(),
                }),
                StatusCode::UNPROCESSABLE_ENTITY,
                serde_json::json!({
                    "error": "unprocessable_entity",
                    "description": "Validation failed",
                    "errors": {},
                }),
            ),
            (
                Error::Message("boom".to_string()),
                StatusCode::INTERNAL_SERVER_ERROR,
                internal.clone(),
            ),
            (
                Error::InternalServerError,
                StatusCode::INTERNAL_SERVER_ERROR,
                internal.clone(),
            ),
            (
                Error::IO(std::io::Error::other("disk")),
                StatusCode::INTERNAL_SERVER_ERROR,
                internal.clone(),
            ),
            (
                Error::TaskNotFound("t".to_string()),
                StatusCode::INTERNAL_SERVER_ERROR,
                internal.clone(),
            ),
            (
                Error::Any("x".into()),
                StatusCode::INTERNAL_SERVER_ERROR,
                internal.clone(),
            ),
            (
                Error::NotFound.bt(),
                StatusCode::NOT_FOUND,
                serde_json::json!({"error": "not_found", "description": "Resource was not found"}),
            ),
        ];
        #[cfg(loco_db)]
        cases.extend([
            (
                Error::Model(ModelError::EntityNotFound),
                StatusCode::NOT_FOUND,
                serde_json::json!({"error": "not_found", "description": "Resource was not found"}),
            ),
            (
                Error::Model(ModelError::EntityAlreadyExists),
                StatusCode::CONFLICT,
                serde_json::json!({"error": "conflict", "description": "Resource already exists"}),
            ),
        ]);

        for (err, status, body) in cases {
            let label = format!("{err:?}");
            let (got_status, got_body) = response_json(err).await;
            assert_eq!(got_status, status, "{label}");
            assert_eq!(got_body, body, "{label}");
        }
    }

    #[derive(Debug, thiserror::Error)]
    enum OrderError {
        #[error("order {0} already shipped")]
        Shipped(i32),
        #[error("ledger at 10.0.0.7 refused")]
        Ledger,
    }

    impl crate::errors::HttpError for OrderError {
        fn status(&self) -> StatusCode {
            match self {
                Self::Shipped(_) => StatusCode::CONFLICT,
                Self::Ledger => StatusCode::BAD_GATEWAY,
            }
        }

        fn code(&self) -> &str {
            match self {
                Self::Shipped(_) => "order_shipped",
                Self::Ledger => "ledger_unavailable",
            }
        }
    }

    #[tokio::test]
    async fn http_error_maps_status_and_code() {
        let (status, json) = response_json(OrderError::Shipped(7).into()).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(
            json,
            serde_json::json!({
                "error": "order_shipped",
                "description": "order 7 already shipped"
            })
        );

        // A 5xx keeps its code but not its text.
        let (status, json) = response_json(OrderError::Ledger.into()).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY);
        assert_eq!(json, serde_json::json!({ "error": "ledger_unavailable" }));
    }

    #[tokio::test]
    async fn every_error_response_carries_error_info() {
        let cases = [
            (
                Error::NotFound,
                ErrorInfo {
                    status: StatusCode::NOT_FOUND,
                    code: "not_found".to_string(),
                    description: Some("Resource was not found".to_string()),
                },
            ),
            (
                Error::Message("boom".to_string()),
                ErrorInfo {
                    status: StatusCode::INTERNAL_SERVER_ERROR,
                    code: "internal_server_error".to_string(),
                    description: Some("Internal Server Error".to_string()),
                },
            ),
            (
                Error::Validation(crate::validation::ModelValidationErrors {
                    errors: std::collections::BTreeMap::new(),
                }),
                ErrorInfo {
                    status: StatusCode::UNPROCESSABLE_ENTITY,
                    code: "unprocessable_entity".to_string(),
                    description: Some("Validation failed".to_string()),
                },
            ),
            (
                OrderError::Shipped(1).into(),
                ErrorInfo {
                    status: StatusCode::CONFLICT,
                    code: "order_shipped".to_string(),
                    description: Some("order 1 already shipped".to_string()),
                },
            ),
            (
                OrderError::Ledger.into(),
                ErrorInfo {
                    status: StatusCode::BAD_GATEWAY,
                    code: "ledger_unavailable".to_string(),
                    description: None,
                },
            ),
            (
                Error::NotFound.bt(),
                ErrorInfo {
                    status: StatusCode::NOT_FOUND,
                    code: "not_found".to_string(),
                    description: Some("Resource was not found".to_string()),
                },
            ),
        ];
        for (err, expected) in cases {
            let response = err.into_response();
            assert_eq!(response.extensions().get::<ErrorInfo>(), Some(&expected));
        }
    }

    #[test]
    fn source_chain_lists_every_cause() {
        #[derive(Debug, thiserror::Error)]
        #[error("disk full")]
        struct Disk;
        #[derive(Debug, thiserror::Error)]
        #[error("write failed")]
        struct Write(#[source] Disk);
        #[derive(Debug, thiserror::Error)]
        #[error("order not saved")]
        struct Order(#[source] Write);

        assert_eq!(
            source_chain(&Order(Write(Disk))).as_deref(),
            Some("write failed: disk full")
        );
        assert_eq!(source_chain(&Disk), None);
    }
}
