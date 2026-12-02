//! Per-request settings that code without a `ctx` reads.
//!
//! [`IntoResponse for Error`](crate::Error) has no `AppContext`, so the
//! always-on layer in [`AppRoutes::to_router`](super::AppRoutes::to_router)
//! runs every request with the app's `errors:` config in a task-local, the
//! same way it scopes the clock.

use std::{future::Future, sync::Arc};

use crate::config::{Errors, ValidationResponse};

tokio::task_local! {
    static ERRORS: Arc<Errors>;
}

/// Runs `future` with `errors` as the config error responses are built from.
#[allow(clippy::future_not_send)]
pub(crate) async fn with_errors<F: Future>(errors: Arc<Errors>, future: F) -> F::Output {
    ERRORS.scope(errors, future).await
}

/// How the request being served answers a failed validation. Outside a
/// request (a unit test calling `into_response()` directly) it is the
/// default, [`ValidationResponse::Legacy`].
pub(crate) fn validation_response() -> ValidationResponse {
    ERRORS
        .try_with(|errors| errors.validation_response)
        .unwrap_or_default()
}
