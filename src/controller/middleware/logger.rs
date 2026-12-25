//! Logger Middleware
//!
//! This middleware provides logging functionality for HTTP requests. It uses
//! `TraceLayer` to log detailed information about each request, such as the
//! HTTP method, URI, version, user agent, and an associated request ID.
//! Additionally, it integrates the application's runtime environment
//! into the log context, allowing environment-specific logging (e.g.,
//! "development", "production").

use std::time::Duration;

use axum::{extract::Request, response::Response, Router as AXRouter};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tower_http::{
    classify::{ServerErrorsAsFailures, ServerErrorsFailureClass, SharedClassifier},
    trace::{
        DefaultOnBodyChunk, DefaultOnEos, DefaultOnFailure, DefaultOnRequest, DefaultOnResponse,
        OnFailure as _, TraceLayer,
    },
};

use crate::{
    app::AppContext,
    controller::middleware::{
        request_id::LocoRequestId,
        steps::{self, Next, Step},
        MiddlewareLayer,
    },
    environment::Environment,
    instrumentation, Result,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    #[serde(default)]
    pub enable: bool,
}

/// [`Middleware`] struct responsible for logging HTTP requests.
#[derive(Serialize, Debug)]
pub struct Middleware {
    config: Config,
    environment: Environment,
}

/// Creates a new instance of [`Middleware`] by cloning the [`Config`]
/// configuration.
#[must_use]
pub fn new(config: &Config, environment: &Environment) -> Middleware {
    Middleware {
        config: config.clone(),
        environment: environment.clone(),
    }
}

impl MiddlewareLayer for Middleware {
    /// Returns the name of the middleware
    fn name(&self) -> &'static str {
        "logger"
    }

    /// Returns whether the middleware is enabled or not
    fn is_enabled(&self) -> bool {
        self.config.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        Ok(Some(Box::new(Trace {
            environment: self.environment.clone(),
            layer: TraceLayer::new_for_http()
                .make_span_with(span as fn(&Request) -> tracing::Span)
                .on_failure(failed as fn(ServerErrorsFailureClass, Duration, &tracing::Span)),
        })))
    }

    /// Applies the logger middleware: a `TraceLayer` whose span has the
    /// request's method, URI, version, user agent and request ID, and the
    /// current environment, which it also leaves in the request's extensions.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

struct Trace {
    environment: Environment,
    layer: Layer,
}

type Layer = TraceLayer<
    SharedClassifier<ServerErrorsAsFailures>,
    fn(&Request) -> tracing::Span,
    DefaultOnRequest,
    DefaultOnResponse,
    DefaultOnBodyChunk,
    DefaultOnEos,
    fn(ServerErrorsFailureClass, Duration, &tracing::Span),
>;

/// Says that a request failed, unless its line does. A body that breaks off is
/// told of here in any case: the line is written by then.
fn failed(class: ServerErrorsFailureClass, latency: Duration, span: &tracing::Span) {
    let answered = matches!(class, ServerErrorsFailureClass::StatusCode(_));
    if !answered || instrumentation::readers_of_an_error(true).event {
        DefaultOnFailure::default().on_failure(class, latency, span);
    }
}

impl Step for Trace {
    fn call<'a>(&'a self, mut req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        req.extensions_mut().insert(self.environment.clone());
        Box::pin(steps::through(&self.layer, req, next))
    }
}

/// The span of a request.
fn span(request: &Request) -> tracing::Span {
    let ext = request.extensions();
    let request_id = ext
        .get::<LocoRequestId>()
        .map_or("req-id-none", |r| r.get());
    let user_agent = request
        .headers()
        .get(axum::http::header::USER_AGENT)
        .map_or("", |h| h.to_str().unwrap_or(""));
    let env: &dyn std::fmt::Display = match ext.get::<Environment>() {
        Some(env) => env,
        None => &"",
    };

    tracing::error_span!(
        "http-request",
        "http.method" = tracing::field::display(request.method()),
        "http.uri" = tracing::field::display(crate::instrumentation::masked_uri(request)),
        "http.version" = tracing::field::debug(request.version()),
        "http.user_agent" = tracing::field::display(user_agent),
        "environment" = tracing::field::display(env),
        request_id = tracing::field::display(request_id),
    )
}
