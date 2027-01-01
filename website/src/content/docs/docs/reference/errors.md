---
title: Error model
description: The loco-rs Error enum, its HTTP status mapping, the ErrorDetail JSON body, and the wrap/msg/string/bt constructors.
sidebar:
  order: 8
---

`loco-rs` uses a single crate-wide error type. This page documents its shape, how it becomes an HTTP response, and the helpers for constructing it.

## `Result` and `Error`

- `pub type Result<T, E = Error> = std::result::Result<T, E>` (`src/lib.rs`).
- `pub use self::errors::Error` (`src/lib.rs`) — re-exported at the crate root and in `loco_rs::prelude`.
- `Error` is declared `#[non_exhaustive]` (`src/errors.rs`). Any `match Error { .. }` outside the crate **must** include a wildcard `_ =>` arm — the compiler enforces this. Inside `loco_rs` itself `#[non_exhaustive]` does not apply, and the status map below deliberately does not use a wildcard.

## Variant → HTTP status map

`impl IntoResponse for Error` (`src/controller/mod.rs`) matches on the error and produces `(StatusCode, ErrorDetail)`, then serializes `ErrorDetail` as the JSON response body. The match is **exhaustive on purpose — there is no `_ =>` arm**: every internal/infrastructure variant is listed by name in the arm that maps to 500, so adding a new `Error` variant anywhere in the crate is a compile error here until someone decides what status it should carry, rather than silently becoming a 500.

| Variant | Produced when | HTTP status | Response `ErrorDetail` |
|---|---|---|---|
| `NotFound` | Returned by the `not_found()` helper, or directly. | 404 | `{"error":"not_found","description":"Resource was not found"}` |
| `Unauthorized(String)` | Returned by the `unauthorized(msg)` helper, or directly. The message goes to the log and is **not** sent to the client. | 401 | `{"error":"unauthorized","description":"You do not have permission to access this resource"}` |
| `CustomError(StatusCode, ErrorDetail)` | Constructed directly when the caller wants an arbitrary status and body. | passthrough — whatever `StatusCode` was supplied | passthrough — whatever `ErrorDetail` was supplied |
| `WithBacktrace { inner, backtrace }` | Wraps another error variant; produced by calling `.bt()` on an `Error` (backtrace is only captured when `RUST_BACKTRACE` is set or `logger.pretty_backtrace` is on — see Constructors below). Also prints the inner error (red, underlined) and the filtered backtrace to stderr via `backtrace::print_backtrace`. | passthrough — the wrapped error's own status | passthrough — the wrapped error's own body. The wrapped error answers, so capturing a backtrace never changes the HTTP result (an internal error stays 500 rather than being flattened to 400) |
| `Http(Box<dyn HttpError>)` | `?` on an app error that implements `HttpError` (in the prelude, with a derive of the same name). | the error's `status()` | `{"error":"<code()>","description":"<description()>"}`. By default the code is the status in words (`not_found`, `conflict`) and the description is the error's `Display`, left out for a `5xx` |
| `BadRequest(String)` | Returned by the `bad_request(msg)` helper, or directly. | 400 | `{"error":"Bad Request","description":"<msg>"}` |
| `JsonRejection(JsonRejection)` | Axum's `Json` extractor rejects a malformed/missing request body (surfaced via the `Json<T>` wrapper's `#[from_request(rejection(Error))]`). Logs `tracing::debug!(err = err.body_text(), ...)`. | `err.status()` — axum's own rejection status (commonly 400/415/422) | see [refused requests](#refused-requests) |
| `AxumFormRejection(FormRejection)` | Axum's `Form` extractor rejects a malformed request body. Logs `tracing::debug!(err = err.body_text(), ...)`. | `err.status()` — axum's own rejection status | see [refused requests](#refused-requests) |
| `AxumQueryRejection(QueryRejection)` | `Valid<Query<T>>` rejects the query string. Logs as the one above. | 400 | see [refused requests](#refused-requests) |
| `Multipart(MultipartError)` | A multipart form that cannot be read. | `err.status()` — 413 when it is over the body limit | see [refused requests](#refused-requests) |
| `Validation(ModelValidationErrors)` | A `validator`-crate validation failure converted `#[from] ModelValidationErrors`. | 422 (400 with `errors.validation_response: bad_request`) | `{"error":"unprocessable_entity","description":"Validation failed","errors":{"<field>":["<message>", ..]}}`; with `bad_request`, the 1.x `{"errors": {"<field>": [{code, message, params}]}}` — see [Validate requests](/docs/how-to/validate-requests#4-what-the-client-sees-on-failure) |
| `Orm(Box<loco_orm::Error>)` | `?` on any loco-orm call (with a database feature; `impl From<loco_orm::Error> for Error`). Mapped by `orm_error_response` (`src/controller/mod.rs`), which is also used for `Model(ModelError::Orm(..))`. | by ORM error: `NotFound` → **404**; `Validation` → **422** (as the top-level `Validation`); `UniqueViolation` → **409**; `Stale` (optimistic lock) → **409**; `Aborted` (a callback refused the write) → **422**; `InvalidText` (a NUL character in a text, which PostgreSQL refuses and SQLite stores) and `UnstorableValue` → **400**; `PasswordQueueFull` → **503** with `Retry-After: 5`; anything else → **500**, such as `ValueTooLong` and `ValueOutOfRange`, which a validation is there to catch | `NotFound`: `{"error":"not_found","description":"Resource was not found"}`; `Validation`: as the top-level `Validation`; `UniqueViolation`: `{"error":"conflict","description":"Resource already exists"}`; `Stale`: `{"error":"stale","description":"Resource was changed by someone else"}`; `Aborted`: `{"error":"aborted","description":"The change was refused"}`; `InvalidText` and `UnstorableValue`: `{"error":"bad_request","description":"A text value holds a NUL character"}` (or `A value cannot be stored`); `PasswordQueueFull`: `{"error":"service_unavailable","description":"Try again in a few seconds."}`; otherwise the 500 body. The log has the full text: a database that cannot be reached is named with its host, port and the reason, never the password |
| `Model(ModelError::EntityNotFound)` | A model lookup found no row. `ModelError` converts a loco-orm `NotFound` into this variant. | 404 | `{"error":"not_found","description":"Resource was not found"}` |
| `Model(ModelError::EntityAlreadyExists)` | A model insert collided with an existing row (converted from a loco-orm `UniqueViolation`). | 409 | `{"error":"conflict","description":"Resource already exists"}` |
| `Model(ModelError::Validation(..))` | A model-level validation failure (converted from a loco-orm `Validation`); same status and body as the top-level `Validation`. | 422 (400 with `bad_request`) | as the top-level `Validation` |
| **every remaining variant**, each listed by name in the match | The internal/infrastructure variants (`IO`, `Redis`, `Sqlx`, `Tera`, `YAML`, `Message`, `Any`, `InternalServerError`, the remaining `Model` variants — `Any`, `Message`, `Jwt` — etc.; see the full list below) | **500** | `{"error":"internal_server_error","description":"Internal Server Error"}` |

An error is explained by the line of its request, as in Rails: a `4xx` at `INFO` with `error` (`Error:` in `rails`), a `5xx` at `ERROR` also with `error_details`, `error_causes`, `error_source` and `error_sql`, the statement that failed without its bound values. In development, in tests and where statements are logged, a `4xx` has its details, causes and source too. Where a log has no such line (`compact` and `pretty`, a level above that of the line, an error answered outside a request), the error is an event of its own, `controller_error`, at `ERROR` with `error.msg`, `error.details` and, for an `HttpError` with a source, `error.causes`.

## Refused requests

A request that an extractor refuses (`Json`, `Form`, `Multipart`, `Query`, `Path`) gets the same shape, whether the handler takes Loco's extractor or axum's, on every route drawn in `src/routes.rs`:

| Status | Body |
|---|---|
| 400, the query | `{"error":"Bad Request","description":"The query string is not valid"}` |
| 400, the path | `{"error":"Bad Request","description":"The path is not valid"}` |
| 400, the body | `{"error":"Bad Request"}` |
| 413 | `{"error":"payload_too_large","description":"The request body is too large"}` |
| 415 | `{"error":"unsupported_media_type","description":"The content type of the request is not supported"}` |
| 422 | `{"error":"unprocessable_entity","description":"The request body does not have the expected content"}` |

The reason (``missing field `title` ``) can hold what was sent, so it is in the log, and in development in `debug.exception`. To name a missing field in the answer, [give it a default and a rule](/docs/how-to/validate-requests#4-what-the-client-sees-on-failure).

## `ErrorDetail` — the response body shape

```rust
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
pub struct ErrorDetail {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Box<serde_json::Value>>,
}
```
(`src/controller/mod.rs`)

Constructors:

| Fn | Signature | Behavior |
|---|---|---|
| `ErrorDetail::new` | `new<T1, T2>(error: T1, description: T2) -> Self` | Sets `error`; sets `description` to `None` if the passed description is an empty string, `Some(..)` otherwise. `errors` is always `None`. |
| `ErrorDetail::with_reason` | `with_reason<T>(error: T) -> Self` | Sets only `error`; `description`/`errors` are `None`. |

The body is always wrapped in the crate's own `Json<T>` type (a newtype in `src/controller/mod.rs`), not raw `axum::Json`. A type that fails to serialize there, or in `format::json`, becomes a 500 of this shape; the log names the type and the reason.

## Constructor helpers on `Error`

In `src/errors.rs`:

| Fn | Signature | Notes |
|---|---|---|
| `Error::wrap` | `wrap(err: impl std::error::Error + Send + Sync + 'static) -> Self` | Boxes any error into `Error::Any(Box::new(err))`. Does **not** call `.bt()` (backtrace capture is commented out). |
| `Error::msg` | `msg(err: impl std::error::Error + Send + Sync + 'static) -> Self` | Stringifies the error's `Display` into `Error::Message(err.to_string())`. Also does not capture a backtrace. |
| `Error::string` | `string(s: &str) -> Self` | Builds `Error::Message(s.to_string())` directly from a string slice. `#[must_use]`. |
| `Error::bt` | `bt(self) -> Self` | Captures a `std::backtrace::Backtrace`. If its status is `Disabled` or `Unsupported` (i.e. `RUST_BACKTRACE` is unset and `logger.pretty_backtrace` is off), returns `self` unchanged — no allocation, no wrapping. Otherwise wraps `self` in `Error::WithBacktrace`. `#[must_use]`. |

`OrErr` (in the prelude) adds `.or_err(msg)` / `.or_err_with(|| msg)` on `Result<T, E: std::error::Error + Send + Sync + 'static>` and on `Option<T>`. It produces `Error::Any` whose displayed message is yours and whose `source()` is the original error (none for `Option`). It is not called `context` so it cannot collide with `anyhow::Context`.

Both `wrap`/`msg` are cheap-conversion helpers for turning a foreign `std::error::Error` into the crate's `Error` at a call site (e.g. inside a handler using `.map_err(Error::wrap)`); `bt` is the opt-in backtrace wrapper used internally (e.g. the hand-written `From<serde_json::Error>` impl does `Self::JSON(val).bt()`).

## Controller helper functions

Free functions in `src/controller/mod.rs` for the common HTTP-facing variants, each returning `Result<U>` (i.e. always `Err(..)`):

| Fn | Signature |
|---|---|
| `unauthorized` | `unauthorized<T: Into<String>, U>(msg: T) -> Result<U>` |
| `bad_request` | `bad_request<T: Into<String>, U>(msg: T) -> Result<U>` |
| `not_found` | `not_found<T>() -> Result<T>` |

All three are re-exported from `loco_rs::prelude`.

## Full variant list

The complete `#[non_exhaustive] enum Error` (`src/errors.rs`), with feature gates where present:

| Variant | Feature gate |
|---|---|
| `WithBacktrace { inner: Box<Self>, backtrace: Box<Backtrace> }` | — |
| `Message(String)` | — |
| `QueueProviderMissing` | — |
| `TaskNotFound(String)` | — |
| `NeedsConfirmation(String)` | — |
| `Argument(String)` | — (an argument of a task is missing or wrong: the command ends with status 2) |
| `NoConfig { environment: String, folder: PathBuf }` | — |
| `Scheduler(#[from] crate::scheduler::Error)` | — |
| `Axum(#[from] axum::http::Error)` | — |
| `Tera(#[from] tera::Error)` | — |
| `JSON(serde_json::Error)` | — (hand-rolled `From`, not `#[from]`, so it can call `.bt()`) |
| `JsonRejection(#[from] JsonRejection)` | — |
| `YAMLFile(#[source] serde_yaml::Error, String)` | — |
| `YAML(#[from] serde_yaml::Error)` | — |
| `MissingEnvVars { file: PathBuf, names: Vec<String>, cause: Option<Box<Self>> }` | — |
| `EmailSender(#[from] lettre::error::Error)` | `mailer` |
| `Smtp(#[from] smtp::Error)` | `mailer` |
| `Worker(String)` | — |
| `IO(#[from] std::io::Error)` | — |
| `Orm(Box<loco_orm::Error>)` | `sqlite` or `postgres` (hand-rolled `From<loco_orm::Error>`, boxed to keep `Error` small) |
| `ParseAddress(#[from] AddressError)` | `mailer` |
| `Unauthorized(String)` | — |
| `NotFound` | — |
| `BadRequest(String)` | — |
| `CustomError(StatusCode, ErrorDetail)` | — |
| `Http(Box<dyn HttpError>)` | — (blanket `From<E: HttpError>`) |
| `InternalServerError` | — |
| `InvalidHeaderValue(#[from] InvalidHeaderValue)` | — |
| `InvalidHeaderName(#[from] InvalidHeaderName)` | — |
| `InvalidMethod(#[from] InvalidMethod)` | — |
| `Model(#[from] crate::model::ModelError)` | `sqlite` or `postgres` |
| `Redis(#[from] redis::RedisError)` | `redis` |
| `Sqlx(#[from] sqlx::Error)` | `sqlite` or `postgres` |
| `Storage(#[from] crate::storage::StorageError)` | — |
| `Cache(#[from] crate::cache::CacheError)` | — |
| `Generators(#[from] loco_gen::Error)` | `cli`, in debug builds |
| `VersionCheck(#[from] depcheck::VersionCheckError)` | — |
| `Any(#[from] Box<dyn std::error::Error + Send + Sync>)` | — |
| `Validation(#[from] ModelValidationErrors)` | — |
| `AxumFormRejection(#[from] axum::extract::rejection::FormRejection)` | — |
| `AxumQueryRejection(#[from] axum::extract::rejection::QueryRejection)` | — |
| `Multipart(#[from] axum::extract::multipart::MultipartError)` | — |

## Removed variants (breaking as of the 1.0 error-enum narrowing)

Four variants were removed:

- `EnvVar(#[from] std::env::VarError)`
- `Hash(String)`
- `SemVer(#[from] semver::Error)`
- `TaskJoinError(#[from] tokio::task::JoinError)`

Any code that constructs or `match`es these four no longer compiles.
