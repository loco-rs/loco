//! Catch Panic Middleware for Axum
//!
//! This middleware catches panics that occur during request handling in the
//! application. When a panic occurs, it logs the error and returns an
//! internal server error response. This middleware helps ensure that the
//! application can gracefully handle unexpected errors without crashing the
//! server.
use std::panic::AssertUnwindSafe;

use axum::{extract::Request, response::Response, Router as AXRouter};
use futures_util::{future::BoxFuture, FutureExt as _};
use serde::{Deserialize, Serialize};

use crate::{
    app::AppContext,
    controller::{
        middleware::{
            steps::{self, Next, Step},
            MiddlewareLayer,
        },
        IntoResponse,
    },
    errors,
    instrumentation::{self, scrub},
    Result,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CatchPanic {
    #[serde(default)]
    pub enable: bool,
}

/// Handler function for the [`CatchPanicLayer`] middleware.
///
/// This function processes panics by extracting error messages, logging them,
/// and returning an internal server error response.
#[allow(clippy::needless_pass_by_value)]
fn handle_panic(err: Box<dyn std::any::Any + Send + 'static>) -> axum::response::Response {
    let err =
        scrub::panic_message(&*err).map_or_else(|| "no error details".to_string(), scrub::text);

    if instrumentation::readers_of_an_error(true).event {
        tracing::error!(err.msg = err, "server_panic");
    }
    let response = errors::Error::InternalServerError.into_response();
    instrumentation::panicked(&err);
    response
}

impl MiddlewareLayer for CatchPanic {
    /// Returns the name of the middleware
    fn name(&self) -> &'static str {
        "catch_panic"
    }

    /// Returns whether the middleware is enabled or not
    fn is_enabled(&self) -> bool {
        self.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        Ok(Some(Box::new(Catch)))
    }

    /// Applies the Catch Panic middleware layer to the Axum router.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

struct Catch;

impl Step for Catch {
    fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        // Inside the block, so that a step that panics in its call is caught.
        let run = AssertUnwindSafe(async move { next.run(req).await });
        run.catch_unwind()
            .map(|response| response.unwrap_or_else(handle_panic))
            .boxed()
    }
}

#[cfg(test)]
mod tests {

    use axum::{
        body::Body,
        http::{Method, Request, StatusCode},
        routing::get,
        Router,
    };
    use tower::ServiceExt;

    use super::*;
    use crate::tests_cfg;

    #[tokio::test]
    async fn panic_enabled() {
        let middleware = CatchPanic { enable: true };

        // A named handler with an explicit `()` return: under edition 2024 the
        // never-type fallback no longer coerces `async { panic!() }` (type `!`)
        // to `()`, so an inline closure would fail to implement `Handler`.
        async fn panic_handler() {
            panic!("panic")
        }
        let app = Router::new().route("/", get(panic_handler));
        let app = middleware
            .apply(app)
            .expect("apply middleware")
            .with_state(tests_cfg::app::get_app_context().await);

        let req = Request::builder()
            .uri("/")
            .method(Method::GET)
            .body(Body::empty())
            .expect("request");

        let response = app.oneshot(req).await.expect("valid response");

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[test]
    fn should_be_disabled() {
        let middleware = CatchPanic { enable: false };
        assert!(!middleware.is_enabled());
    }
}
