//! # Application Error Handling

use axum::{
    extract::rejection::JsonRejection,
    http::{
        header::{InvalidHeaderName, InvalidHeaderValue},
        method::InvalidMethod,
        StatusCode,
    },
};
#[cfg(feature = "mailer")]
use lettre::{address::AddressError, transport::smtp};

use crate::{controller::ErrorDetail, depcheck, validation::ModelValidationErrors};

/*
backtrace principles:
- use a plan warapper variant with no 'from' conversion
- hand-code "From" conversion and force capture there with 'bt', which
  will wrap and create backtrace only if RUST_BACKTRACE=1 or
  logger.pretty_backtrace is on.
costs:
- when neither is set, we don't pay for the capture and we dont pay for printing.

 */
impl From<serde_json::Error> for Error {
    #[track_caller]
    fn from(val: serde_json::Error) -> Self {
        crate::instrumentation::error_raised(std::panic::Location::caller());
        Self::JSON(val).bt()
    }
}

/// Application-wide error type.
///
/// Variants are grouped into two regions, in this fixed order:
///
/// 1. **Client-facing / API errors** — conditions that are meaningful to an
///    API caller and are mapped, one by one, to a specific status code by
///    `impl IntoResponse for Error` (see `controller::mod`). This includes
///    [`Error::Model`], since [`crate::model::ModelError`] variants
///    (`EntityNotFound`, `EntityAlreadyExists`, `Validation`) map to distinct
///    client statuses.
/// 2. **Internal / infrastructure errors** — everything else (I/O, DB,
///    queue, template rendering, email, etc.). These do not leak details to
///    callers and are deliberately collapsed to a generic `500 Internal
///    Server Error` by the same `IntoResponse` impl, via explicit (not
///    wildcard) match arms so the compiler forces every new variant to be
///    classified into one of the two regions.
///
/// This grouping is purely organizational: variant names, `#[error(...)]`
/// messages, `#[from]` conversions, and `#[cfg(...)]` gates are unchanged,
/// so it is not a breaking change.
#[derive(thiserror::Error, Debug)]
#[non_exhaustive]
pub enum Error {
    // ─────────────────────────── Client-facing / API errors ───────────────────────────
    #[error("{0}")]
    Message(String),

    // API
    #[error("{0}")]
    Unauthorized(String),

    // API
    #[error("not found")]
    NotFound,

    #[error("{0}")]
    BadRequest(String),

    #[error("{}", custom_error_text(*.0, .1))]
    CustomError(StatusCode, ErrorDetail),

    /// An app error that knows its own status: anything implementing
    /// [`HttpError`], converted by `?` through the blanket `From`. The
    /// response is `{"error": code, "description": description}` with the
    /// error's status.
    #[error("{0}")]
    Http(Box<dyn HttpError>),

    #[error("internal server error")]
    InternalServerError,

    #[error(transparent)]
    JsonRejection(#[from] JsonRejection),

    #[error(transparent)]
    AxumFormRejection(#[from] axum::extract::rejection::FormRejection),

    #[error(transparent)]
    AxumQueryRejection(#[from] axum::extract::rejection::QueryRejection),

    /// A multipart form that cannot be read; one over the body limit is `413`.
    #[error(transparent)]
    Multipart(#[from] axum::extract::multipart::MultipartError),

    #[error(transparent)]
    Validation(#[from] ModelValidationErrors),

    #[cfg(loco_db)]
    // Model
    #[error(transparent)]
    Model(#[from] crate::model::ModelError),

    // ─────────────────────────── Internal / infrastructure errors ─────────────────────
    #[error("{inner}\n{backtrace}")]
    WithBacktrace {
        inner: Box<Self>,
        backtrace: Box<std::backtrace::Backtrace>,
    },

    #[error(
        "error while running worker: no queue provider populated in context. Did you configure \
         BackgroundQueue and connection details in `queue` in your config file?"
    )]
    QueueProviderMissing,

    #[error("task not found: '{0}'")]
    TaskNotFound(String),

    #[error("needs confirmation: {0}")]
    NeedsConfirmation(String),

    /// An argument that a command or task needs is missing or cannot be used.
    /// The command line ends with status 2.
    #[error("{0}")]
    Argument(String),

    /// There is no configuration file for the environment.
    #[error("no configuration file for `{environment}` in `{}`", .folder.display())]
    NoConfig {
        /// The environment, e.g. `production`.
        environment: String,
        /// The folder looked in.
        folder: std::path::PathBuf,
    },

    #[error(transparent)]
    Scheduler(#[from] crate::scheduler::Error),

    #[error(transparent)]
    Axum(#[from] axum::http::Error),

    #[error(transparent)]
    Tera(#[from] tera::Error),

    #[error(transparent)]
    JSON(serde_json::Error),

    #[error("cannot parse `{1}`: {0}")]
    YAMLFile(#[source] serde_yaml::Error, String),

    #[error(transparent)]
    YAML(#[from] serde_yaml::Error),

    /// A config file uses `get_env` for variables that are not set and have
    /// no `default=`. Lists every one, so a deploy fixes them all at once.
    #[error(
        "{} references environment variables that are not set:\n  {}\nSet them, give \
         `get_env` a `default=`, or add them to .env (non-production only).",
        .file.display(),
        .names.join(", ")
    )]
    MissingEnvVars {
        /// The config file being rendered.
        file: std::path::PathBuf,
        /// The missing variable names, sorted.
        names: Vec<String>,
        /// A rendering error the missing values caused downstream (e.g.
        /// `"" | int`), kept as context.
        #[source]
        cause: Option<Box<Self>>,
    },

    #[cfg(feature = "mailer")]
    #[error("Error sending email: '{0}'")]
    EmailSender(#[from] lettre::error::Error),

    #[cfg(feature = "mailer")]
    #[error("Error sending email (smtp): '{0}'")]
    Smtp(#[from] smtp::Error),

    #[error("Worker error: {0}")]
    Worker(String),

    #[error(transparent)]
    IO(#[from] std::io::Error),

    /// A loco-orm error. Maps to a status in the response (`NotFound` 404,
    /// `UniqueViolation` 409, ...); see `controller::orm_error_response`.
    /// Boxed so `Error` stays small; `?` on a `loco_orm::Error` still works.
    #[cfg(loco_db)]
    #[error(transparent)]
    Orm(Box<loco_orm::Error>),

    #[cfg(feature = "mailer")]
    #[error(transparent)]
    ParseAddress(#[from] AddressError),

    #[error(transparent)]
    InvalidHeaderValue(#[from] InvalidHeaderValue),

    #[error(transparent)]
    InvalidHeaderName(#[from] InvalidHeaderName),

    #[error(transparent)]
    InvalidMethod(#[from] InvalidMethod),

    #[cfg(feature = "redis")]
    #[error(transparent)]
    Redis(#[from] redis::RedisError),

    #[cfg(loco_db)]
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),

    #[error(transparent)]
    Storage(#[from] crate::storage::StorageError),

    #[error(transparent)]
    Cache(#[from] crate::cache::CacheError),

    #[cfg(all(debug_assertions, feature = "cli"))]
    #[error(transparent)]
    Generators(#[from] loco_gen::Error),

    #[error(transparent)]
    VersionCheck(#[from] depcheck::VersionCheckError),

    #[error(transparent)]
    Any(#[from] Box<dyn std::error::Error + Send + Sync>),
}

#[cfg(loco_db)]
impl From<loco_orm::Error> for Error {
    #[track_caller]
    fn from(err: loco_orm::Error) -> Self {
        crate::instrumentation::error_raised(std::panic::Location::caller());
        Self::Orm(Box::new(err))
    }
}

/// A `db.transaction_with(..)` block can return `loco_rs::Result`: a database error carried
/// inside is what `TxOptions::retry` looks at, and any other error never re-runs the block.
#[cfg(loco_db)]
impl loco_orm::AsDbError for Error {
    fn as_db_error(&self) -> Option<&loco_orm::Error> {
        match self {
            Self::Orm(err) => Some(err),
            Self::Model(err) => err.as_db_error(),
            _ => None,
        }
    }
}

impl Error {
    #[track_caller]
    pub fn wrap(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        crate::instrumentation::error_raised(std::panic::Location::caller());
        Self::Any(Box::new(err)) //.bt()
    }

    #[track_caller]
    pub fn msg(err: impl std::error::Error + Send + Sync + 'static) -> Self {
        crate::instrumentation::error_raised(std::panic::Location::caller());
        Self::Message(err.to_string()) //.bt()
    }
    #[must_use]
    #[track_caller]
    pub fn string(s: &str) -> Self {
        crate::instrumentation::error_raised(std::panic::Location::caller());
        Self::Message(s.to_string())
    }
    /// An error of a command that names its `code` and the next step.
    #[track_caller]
    pub(crate) fn coded(
        code: &'static str,
        message: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self::wrap(Coded {
            code,
            message: message.into(),
            hint: hint.into(),
        })
    }

    #[must_use]
    pub fn bt(self) -> Self {
        let backtrace = crate::backtrace::capture();
        match backtrace.status() {
            std::backtrace::BacktraceStatus::Disabled
            | std::backtrace::BacktraceStatus::Unsupported => self,
            _ => Self::WithBacktrace {
                inner: Box::new(self),
                backtrace: Box::new(backtrace),
            },
        }
    }
}

/// The `code` of a command refused because it would destroy the data of production.
#[cfg(any(loco_db, feature = "cli"))]
pub(crate) const PROTECTED: &str = "protected_environment";

/// What [`Error::coded`] makes; the command line takes it apart again.
#[derive(Debug)]
#[cfg_attr(not(feature = "cli"), allow(dead_code))]
pub(crate) struct Coded {
    pub code: &'static str,
    pub message: String,
    pub hint: String,
}

impl std::fmt::Display for Coded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.message, self.hint)
    }
}

impl std::error::Error for Coded {}

/// An error with a message of your own on top of the one that caused it.
/// Display shows the message; the cause stays reachable through `source()`.
#[derive(Debug)]
struct Contextual {
    msg: String,
    source: Option<Box<dyn std::error::Error + Send + Sync>>,
}

impl std::fmt::Display for Contextual {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.msg)
    }
}

impl std::error::Error for Contextual {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source
            .as_deref()
            .map(|e| e as &(dyn std::error::Error + 'static))
    }
}

/// Turn a foreign `Result` or `Option` into a [`crate::Result`] with a message
/// of your own, so `?` works without a hand-written `map_err`.
///
/// ```
/// use loco_rs::prelude::*;
///
/// fn port(raw: &str) -> Result<u16> {
///     raw.parse::<u16>().or_err("invalid port")
/// }
///
/// fn first(items: &[u8]) -> Result<u8> {
///     items.first().copied().or_err("no items")
/// }
///
/// assert_eq!(port("80").unwrap(), 80);
/// assert_eq!(port("x").unwrap_err().to_string(), "invalid port");
/// assert_eq!(first(&[]).unwrap_err().to_string(), "no items");
/// ```
///
/// For a `Result` the original error is kept as the `source()` of the new one,
/// so logs and `std::error::Error::source` walkers still see the whole chain.
/// The result is [`Error::Any`], which responds with a generic `500`; use
/// `Error::BadRequest` and friends when the caller should see the message.
///
/// The method is named `or_err` rather than `context` so it never collides
/// with `anyhow::Context` when both are in scope.
pub trait OrErr<T> {
    /// # Errors
    /// Returns [`Error::Any`] carrying `msg`, with the original error as its
    /// source when there is one.
    fn or_err(self, msg: impl Into<String>) -> crate::Result<T>;

    /// Like [`OrErr::or_err`], but the message is built only on failure.
    ///
    /// # Errors
    /// Same as [`OrErr::or_err`].
    fn or_err_with<S: Into<String>>(self, f: impl FnOnce() -> S) -> crate::Result<T>;
}

impl<T, E> OrErr<T> for std::result::Result<T, E>
where
    E: std::error::Error + Send + Sync + 'static,
{
    fn or_err(self, msg: impl Into<String>) -> crate::Result<T> {
        self.or_err_with(|| msg)
    }

    fn or_err_with<S: Into<String>>(self, f: impl FnOnce() -> S) -> crate::Result<T> {
        self.map_err(|source| {
            Error::wrap(Contextual {
                msg: f().into(),
                source: Some(Box::new(source)),
            })
        })
    }
}

impl<T> OrErr<T> for Option<T> {
    fn or_err(self, msg: impl Into<String>) -> crate::Result<T> {
        self.or_err_with(|| msg)
    }

    fn or_err_with<S: Into<String>>(self, f: impl FnOnce() -> S) -> crate::Result<T> {
        self.ok_or_else(|| {
            Error::wrap(Contextual {
                msg: f().into(),
                source: None,
            })
        })
    }
}

/// Paths the `#[derive(HttpError)]` output names, so an app does not need
/// `axum`/`http` as its own dependency. Not public API.
#[doc(hidden)]
pub mod __private {
    pub use axum::http::StatusCode;
}

/// The `snake_case` code a status answers with when nothing more specific is given.
///
/// `"not_found"` for `404`, `"conflict"` for `409`,
/// `"internal_server_error"` for `500`. The same words the framework's own
/// error bodies use.
///
/// ```
/// use axum::http::StatusCode;
/// use loco_rs::errors::canonical_code;
///
/// assert_eq!(canonical_code(StatusCode::NOT_FOUND), "not_found");
/// assert_eq!(canonical_code(StatusCode::UNPROCESSABLE_ENTITY), "unprocessable_entity");
/// ```
#[must_use]
pub fn canonical_code(status: StatusCode) -> &'static str {
    match status.as_u16() {
        400 => "bad_request",
        401 => "unauthorized",
        402 => "payment_required",
        403 => "forbidden",
        404 => "not_found",
        405 => "method_not_allowed",
        406 => "not_acceptable",
        408 => "request_timeout",
        409 => "conflict",
        410 => "gone",
        411 => "length_required",
        412 => "precondition_failed",
        413 => "payload_too_large",
        414 => "uri_too_long",
        415 => "unsupported_media_type",
        416 => "range_not_satisfiable",
        417 => "expectation_failed",
        418 => "im_a_teapot",
        421 => "misdirected_request",
        422 => "unprocessable_entity",
        423 => "locked",
        424 => "failed_dependency",
        426 => "upgrade_required",
        428 => "precondition_required",
        429 => "too_many_requests",
        431 => "request_header_fields_too_large",
        451 => "unavailable_for_legal_reasons",
        500 => "internal_server_error",
        501 => "not_implemented",
        502 => "bad_gateway",
        503 => "service_unavailable",
        504 => "gateway_timeout",
        505 => "http_version_not_supported",
        507 => "insufficient_storage",
        508 => "loop_detected",
        _ if status.is_client_error() => "client_error",
        _ if status.is_server_error() => "server_error",
        _ => "error",
    }
}

/// What the log and the error reports say of a [`Error::CustomError`]: its code
/// and description, else its status. Its field errors stay out: they can hold
/// what a client sent.
fn custom_error_text(status: StatusCode, detail: &ErrorDetail) -> String {
    let parts: Vec<&str> = [&detail.error, &detail.description]
        .into_iter()
        .filter_map(Option::as_deref)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        status.to_string()
    } else {
        parts.join(": ")
    }
}

/// An error that knows which HTTP status it is.
///
/// Implement it on an app error enum and `?` turns that error into
/// [`Error::Http`] in any handler returning [`crate::Result`]; the response
/// is the framework's usual `{"error": code, "description": description}`
/// with [`HttpError::status`]. Rails gets the same from
/// `rescue_from MyError, with: ...`.
///
/// ```
/// use axum::http::StatusCode;
/// use loco_rs::prelude::*;
///
/// #[derive(Debug, thiserror::Error)]
/// pub enum OrderError {
///     #[error("order {0} already shipped")]
///     Shipped(i32),
///     #[error(transparent)]
///     Io(#[from] std::io::Error),
/// }
///
/// impl HttpError for OrderError {
///     fn status(&self) -> StatusCode {
///         match self {
///             Self::Shipped(_) => StatusCode::CONFLICT,
///             Self::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
///         }
///     }
///     fn code(&self) -> &str {
///         match self {
///             Self::Shipped(_) => "order_shipped",
///             Self::Io(_) => "internal_server_error",
///         }
///     }
/// }
///
/// fn check(id: i32) -> std::result::Result<(), OrderError> {
///     Err(OrderError::Shipped(id))
/// }
///
/// fn ship(id: i32) -> Result<()> {
///     check(id)?;
///     Ok(())
/// }
///
/// assert!(matches!(ship(1), Err(Error::Http(_))));
/// ```
///
/// An app that already wrote `impl From<OrderError> for loco_rs::Error`
/// replaces that impl with this trait; keeping both is a conflicting-impl
/// error.
pub trait HttpError: std::error::Error + Send + Sync + 'static {
    /// The response status.
    fn status(&self) -> StatusCode;

    /// The `"error"` field of the response body. Defaults to
    /// [`canonical_code`] of the status.
    fn code(&self) -> &str {
        canonical_code(self.status())
    }

    /// The `"description"` field of the response body: what the client is
    /// told. Defaults to the error's `Display` text for a `4xx`, and to
    /// nothing for a `5xx`, so an internal message never leaks.
    fn description(&self) -> Option<String> {
        (!self.status().is_server_error()).then(|| self.to_string())
    }
}

// Coherence: `HttpError` is local, and `Error` does not implement it, so this
// cannot overlap `impl<T> From<T> for T` or the `#[from]` impls on `Error`.
// No other crate can implement `HttpError` for a type foreign to it.
impl<E: HttpError> From<E> for Error {
    fn from(err: E) -> Self {
        Self::Http(Box::new(err))
    }
}

/// Turn "nothing found" into [`Error::NotFound`], a `404`, so a lookup is
/// one line: Rails' `find` raising `RecordNotFound`.
///
/// ```
/// use loco_rs::prelude::*;
///
/// fn pick(items: &[u8], i: usize) -> Result<u8> {
///     items.get(i).copied().or_404()
/// }
///
/// assert_eq!(pick(&[7], 0).unwrap(), 7);
/// assert!(matches!(pick(&[], 0), Err(Error::NotFound)));
/// ```
///
/// On a database lookup it takes the whole `orm::Result<Option<_>>`, so
/// there is one `?`:
///
/// ```rust,ignore (needs an app)
/// let post = Post::find_by(Post::id.eq(id)).await.or_404()?;
/// ```
///
/// An `Err` passes through unchanged (a database error is still a `500`).
pub trait OrNotFound<T> {
    /// # Errors
    /// [`Error::NotFound`] when there is no value; for a `Result`, its own
    /// error converted into [`Error`].
    fn or_404(self) -> crate::Result<T>;
}

impl<T> OrNotFound<T> for Option<T> {
    fn or_404(self) -> crate::Result<T> {
        self.ok_or(Error::NotFound)
    }
}

impl<T, E: Into<Error>> OrNotFound<T> for std::result::Result<Option<T>, E> {
    fn or_404(self) -> crate::Result<T> {
        match self {
            Ok(Some(value)) => Ok(value),
            Ok(None) => Err(Error::NotFound),
            Err(err) => Err(err.into()),
        }
    }
}

#[cfg(test)]
mod http_error_tests {
    use super::*;

    #[derive(Debug, thiserror::Error)]
    enum OrderError {
        #[error("order {0} already shipped")]
        Shipped(i32),
        #[error("ledger offline at 10.0.0.7")]
        Ledger,
    }

    impl HttpError for OrderError {
        fn status(&self) -> StatusCode {
            match self {
                Self::Shipped(_) => StatusCode::CONFLICT,
                Self::Ledger => StatusCode::SERVICE_UNAVAILABLE,
            }
        }
    }

    #[test]
    fn a_custom_error_names_its_reason() {
        let text = |detail| Error::CustomError(StatusCode::CONFLICT, detail).to_string();
        assert_eq!(
            text(ErrorDetail::new("out_of_stock", "None left")),
            "out_of_stock: None left"
        );
        assert_eq!(text(ErrorDetail::with_reason("gone")), "gone");
        let fields = ErrorDetail {
            error: None,
            description: None,
            errors: Some(Box::new(serde_json::json!({ "password": "hunter2" }))),
        };
        assert_eq!(text(fields), "409 Conflict");
    }

    #[test]
    fn default_code_is_canonical_for_the_status() {
        assert_eq!(OrderError::Shipped(1).code(), "conflict");
        assert_eq!(OrderError::Ledger.code(), "service_unavailable");
    }

    #[test]
    fn default_description_shows_4xx_text_and_hides_5xx_text() {
        assert_eq!(
            OrderError::Shipped(3).description().as_deref(),
            Some("order 3 already shipped")
        );
        assert_eq!(OrderError::Ledger.description(), None);
    }

    #[test]
    fn question_mark_converts_into_error_http() {
        fn check() -> std::result::Result<(), OrderError> {
            Err(OrderError::Shipped(9))
        }
        fn ship() -> crate::Result<()> {
            check()?;
            Ok(())
        }
        let err = ship().unwrap_err();
        let Error::Http(inner) = &err else {
            panic!("expected Error::Http, got {err:?}")
        };
        assert_eq!(inner.status(), StatusCode::CONFLICT);
        assert_eq!(err.to_string(), "order 9 already shipped");
    }

    #[test]
    fn or_404_on_option() {
        assert_eq!(Some(1).or_404().unwrap(), 1);
        assert!(matches!(None::<u8>.or_404(), Err(Error::NotFound)));
    }

    #[test]
    fn or_404_on_result_of_option() {
        let found: std::result::Result<Option<u8>, std::io::Error> = Ok(Some(2));
        assert_eq!(found.or_404().unwrap(), 2);

        let missing: std::result::Result<Option<u8>, std::io::Error> = Ok(None);
        assert!(matches!(missing.or_404(), Err(Error::NotFound)));
    }

    #[test]
    fn or_404_passes_errors_through() {
        let failed: std::result::Result<Option<u8>, std::io::Error> =
            Err(std::io::Error::other("disk"));
        let err = failed.or_404().unwrap_err();
        assert!(matches!(err, Error::IO(_)), "got {err:?}");
    }

    #[test]
    fn canonical_codes() {
        assert_eq!(canonical_code(StatusCode::NOT_FOUND), "not_found");
        assert_eq!(canonical_code(StatusCode::CONFLICT), "conflict");
        assert_eq!(
            canonical_code(StatusCode::INTERNAL_SERVER_ERROR),
            "internal_server_error"
        );
        assert_eq!(
            canonical_code(StatusCode::from_u16(499).unwrap()),
            "client_error"
        );
    }
}

#[cfg(test)]
mod or_err_tests {

    use super::*;

    #[test]
    fn result_keeps_source_chain() {
        let err = "x".parse::<u8>().or_err("bad number").unwrap_err();
        assert_eq!(err.to_string(), "bad number");
        let Error::Any(inner) = &err else {
            panic!("expected Error::Any, got {err:?}")
        };
        let cause = inner.source().expect("source preserved");
        assert!(cause.is::<std::num::ParseIntError>());
    }

    #[test]
    fn option_none_has_message_and_no_source() {
        let err = None::<u8>.or_err("missing").unwrap_err();
        assert_eq!(err.to_string(), "missing");
        let Error::Any(inner) = &err else {
            panic!("expected Error::Any")
        };
        assert!(inner.source().is_none());
    }

    #[test]
    fn ok_values_pass_through_and_lazy_message_is_not_built() {
        assert_eq!("7".parse::<u8>().or_err("no").unwrap(), 7);
        assert_eq!(
            Some(1)
                .or_err_with(|| -> String { panic!("built eagerly") })
                .unwrap(),
            1
        );
    }

    #[test]
    fn lazy_message_on_failure() {
        let err = None::<u8>.or_err_with(|| format!("id {}", 3)).unwrap_err();
        assert_eq!(err.to_string(), "id 3");
    }
}

#[cfg(all(test, loco_db))]
mod as_db_error_tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::time::Duration;

    use loco_orm::{Retry, TxOptions};

    use super::Error;

    async fn runs(fail_with: fn() -> Error) -> (u32, crate::Result<u32>) {
        let db = loco_orm::Db::connect("sqlite::memory:").await.unwrap();
        let runs = AtomicU32::new(0);
        let options = TxOptions::new()
            .retry(Retry::times(3).backoff(Duration::ZERO, Duration::from_millis(1)));
        let out = db
            .transaction_with(options, async |_tx| -> crate::Result<u32> {
                if runs.fetch_add(1, Ordering::SeqCst) == 0 {
                    return Err(fail_with());
                }
                Ok(7)
            })
            .await;
        (runs.load(Ordering::SeqCst), out)
    }

    #[tokio::test]
    async fn a_wrapped_retryable_database_error_reruns_the_block() {
        let (n, out) = runs(|| loco_orm::Error::SerializationFailure.into()).await;
        assert_eq!(n, 2);
        assert_eq!(out.unwrap(), 7);
        let (n, out) =
            runs(|| crate::model::ModelError::from(loco_orm::Error::Deadlock).into()).await;
        assert_eq!(n, 2);
        assert_eq!(out.unwrap(), 7);
    }

    #[tokio::test]
    async fn an_app_error_ends_the_block_without_a_rerun() {
        let (n, out) = runs(|| Error::Message("out of stock".into())).await;
        assert_eq!(n, 1);
        assert!(matches!(out, Err(Error::Message(m)) if m == "out of stock"));
    }
}
