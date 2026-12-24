//! Per-request settings that code without a `ctx` reads.
//!
//! [`IntoResponse for Error`](crate::Error) has no `AppContext`, so the
//! always-on layer in [`scope_requests`](super::scope_requests)
//! runs every request with the app's `errors:` config in a task-local, the
//! same way it scopes the clock.
//!
//! The functions that run a future in a scope are not `async`: an `async fn`
//! holds the future it is given twice, and one inside the other they double it
//! at every step, on a worker thread's 2 MB stack.

use std::{future::Future, sync::Arc};

use crate::{
    app::AppContext,
    config::{Errors, ValidationResponse},
    controller::routing::RouteTable,
};

tokio::task_local! {
    static ERRORS: Arc<Errors>;
    static ROUTES: RouteTable;
    static CONTEXT: Arc<AppContext>;
}

/// Runs `future` with `errors` as the config error responses are built from.
#[allow(clippy::future_not_send)]
pub fn with_errors<F: Future>(errors: Arc<Errors>, future: F) -> impl Future<Output = F::Output> {
    ERRORS.scope(errors, future)
}

/// The config error responses are built from; `None` outside a request.
#[cfg(loco_db)]
pub fn errors() -> Option<Arc<Errors>> {
    ERRORS.try_with(Clone::clone).ok()
}

/// How the request being served answers a failed validation. Outside a
/// request (a unit test calling `into_response()` directly) it is the
/// default, [`ValidationResponse::UnprocessableEntity`].
pub fn validation_response() -> ValidationResponse {
    ERRORS
        .try_with(|errors| errors.validation_response)
        .unwrap_or_default()
}

/// Runs `future` with `ctx` as the app it belongs to.
#[allow(clippy::future_not_send)]
pub fn with_context<F: Future>(ctx: Arc<AppContext>, future: F) -> impl Future<Output = F::Output> {
    CONTEXT.scope(ctx, future)
}

/// Runs `f` with `ctx` as the app running: the synchronous [`with_context`].
pub fn sync_with_context<R>(ctx: Arc<AppContext>, f: impl FnOnce() -> R) -> R {
    CONTEXT.sync_scope(ctx, f)
}

/// The app running this request, job or task; `None` outside them. A tower layer
/// on a route and a model callback have no other way to it.
pub fn context() -> Option<Arc<AppContext>> {
    CONTEXT.try_with(Clone::clone).ok()
}

/// Runs `future` with `routes` as the table `path()` builds URLs from.
#[allow(clippy::future_not_send)]
pub fn with_routes<F: Future>(routes: RouteTable, future: F) -> impl Future<Output = F::Output> {
    ROUTES.scope(routes, future)
}

/// Runs `f` with `routes` as the table `path()` builds URLs from: the
/// synchronous [`with_routes`].
pub fn sync_with_routes<R>(routes: RouteTable, f: impl FnOnce() -> R) -> R {
    ROUTES.sync_scope(routes, f)
}

/// The route table of the request being served; `None` outside a request.
pub fn routes() -> Option<RouteTable> {
    ROUTES.try_with(Clone::clone).ok()
}
