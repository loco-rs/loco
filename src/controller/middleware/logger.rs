//! Logger Middleware
//!
//! This middleware provides logging functionality for HTTP requests. It uses
//! `TraceLayer` to log detailed information about each request, such as the
//! HTTP method, URI, version, user agent, and an associated request ID.
//! Additionally, it integrates the application's runtime environment
//! into the log context, allowing environment-specific logging (e.g.,
//! "development", "production").

use std::{
    pin::Pin,
    task::{Context, Poll},
    time::{Duration, Instant},
};

use axum::{
    body::{Body, Bytes, HttpBody},
    extract::Request,
    response::Response,
    Router as AXRouter,
};
use futures_util::future::BoxFuture;
use http_body::{Frame, SizeHint};
use serde::{Deserialize, Serialize};
use tower_http::{
    classify::{ServerErrorsAsFailures, ServerErrorsFailureClass, SharedClassifier},
    trace::{
        DefaultOnBodyChunk, DefaultOnEos, DefaultOnFailure, DefaultOnRequest, DefaultOnResponse,
        OnFailure as _, TraceLayer,
    },
};
use tracing::{enabled, Instrument as _, Level, Span};

use crate::{
    app::AppContext,
    controller::{
        middleware::{
            steps::{self, Next, Step},
            MiddlewareLayer,
        },
        scoped_body::is_complete,
    },
    environment::Environment,
    instrumentation,
    logger::late::request_span,
    Result,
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
                .make_span_with(made_span as fn(&Request) -> Span)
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
/// told of in any case: the line is written by then.
fn failed(class: ServerErrorsFailureClass, latency: Duration, span: &tracing::Span) {
    let answered = matches!(class, ServerErrorsFailureClass::StatusCode(_));
    if !answered || instrumentation::readers_of_an_error(true).event {
        DefaultOnFailure::default().on_failure(class, latency, span);
    }
}

/// The span [`Trace`] made for a request that it hands to the layer.
#[derive(Clone)]
struct Made(Span);

fn made_span(req: &Request) -> Span {
    let made = req.extensions().get::<Made>();
    made.map_or_else(|| request_span(req), |made| made.0.clone())
}

/// Whether the lines the layer has for each request, all at DEBUG, are read.
/// Asked inside the request's span, which a filter may name.
fn says_more() -> bool {
    enabled!(target: "tower_http::trace::on_request", Level::DEBUG)
        || enabled!(target: "tower_http::trace::on_response", Level::DEBUG)
        || enabled!(target: "tower_http::trace::on_eos", Level::DEBUG)
}

/// `response` with a body that app code may still have to make polled inside
/// `span`, for its lines to say which request they are of, and told of when it
/// breaks off, which the layer does not do.
fn in_span(response: Response, span: Span, started: Instant) -> Response {
    if is_complete(response.body()) {
        return response;
    }
    response.map(|inner| {
        Body::new(BodyInSpan {
            inner,
            span,
            started: Some(started),
        })
    })
}

struct BodyInSpan {
    inner: Body,
    span: Span,
    /// When the request came in, until its body breaks off.
    started: Option<Instant>,
}

impl HttpBody for BodyInSpan {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<std::result::Result<Frame<Bytes>, axum::Error>>> {
        let this = self.get_mut();
        let _entered = this.span.enter();
        let polled = Pin::new(&mut this.inner).poll_frame(cx);
        if let Poll::Ready(Some(Err(err))) = &polled
            && let Some(started) = this.started.take()
        {
            let class = ServerErrorsFailureClass::Error(err.to_string());
            failed(class, started.elapsed(), &this.span);
        }
        polled
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

impl Step for Trace {
    fn call<'a>(&'a self, mut req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        req.extensions_mut().insert(self.environment.clone());
        let started = Instant::now();
        let span = request_span(&req);
        let entered = span.enter();
        if says_more() {
            drop(entered);
            req.extensions_mut().insert(Made(span.clone()));
            let run = steps::through(&self.layer, req, next);
            return Box::pin(async move { in_span(run.await, span, started) });
        }
        let run = next.run(req);
        drop(entered);
        Box::pin(async move {
            let response = run.instrument(span.clone()).await;
            let status = response.status();
            if status.is_server_error() {
                let class = ServerErrorsFailureClass::StatusCode(status);
                span.in_scope(|| failed(class, started.elapsed(), &span));
            }
            in_span(response, span, started)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::{response::IntoResponse, routing::get};
    use futures_util::StreamExt as _;
    use tower::ServiceExt as _;
    use tracing_subscriber::{layer::SubscriberExt as _, registry::LookupSpan, EnvFilter};

    use super::*;
    use crate::tests_cfg::app::get_app_context;

    /// The events written, each after the spans it was written in.
    #[derive(Clone, Default)]
    struct Events(Arc<Mutex<Vec<String>>>);

    impl<S: tracing::Subscriber + for<'a> LookupSpan<'a>> tracing_subscriber::Layer<S> for Events {
        fn on_event(
            &self,
            event: &tracing::Event<'_>,
            ctx: tracing_subscriber::layer::Context<'_, S>,
        ) {
            struct Message(String);
            impl tracing::field::Visit for Message {
                fn record_debug(
                    &mut self,
                    field: &tracing::field::Field,
                    value: &dyn std::fmt::Debug,
                ) {
                    if field.name() == "message" {
                        self.0 = format!("{value:?}");
                    }
                }
            }
            let mut message = Message(String::new());
            event.record(&mut message);
            let spans = ctx.event_scope(event).into_iter().flatten();
            let mut told: Vec<_> = spans.map(|span| span.name().to_string()).collect();
            told.push(message.0);
            self.0.lock().unwrap().push(told.join(": "));
        }
    }

    /// What a request for a streamed page writes, at the levels `filter` has.
    async fn events(filter: &str) -> Vec<String> {
        let (events, page) = streamed(filter, vec![Ok("page")]).await;
        assert_eq!(page.unwrap(), "page");
        events
    }

    /// What a request for a page of `frames` writes, and the page.
    async fn streamed(
        filter: &str,
        frames: Vec<std::result::Result<&'static str, &'static str>>,
    ) -> (Vec<String>, std::result::Result<Bytes, axum::Error>) {
        let action = || async {
            tracing::info!("in the action");
            let frames = futures_util::stream::iter(frames).inspect(|frame| {
                if frame.is_ok() {
                    tracing::info!("in the body");
                }
            });
            Body::from_stream(frames).into_response()
        };
        let config = Config { enable: true };
        let app = AXRouter::new().route("/", get(action));
        let app = new(&config, &Environment::Test).apply(app).unwrap();
        let app: AXRouter = app.with_state(get_app_context().await);

        let events = Events::default();
        // See `the_log_names_the_setting` of `host_authorization`.
        let _second = tracing::Dispatch::new(tracing_subscriber::registry());
        let subscriber = tracing_subscriber::registry()
            .with(EnvFilter::new(filter))
            .with(events.clone());
        let guard = tracing::subscriber::set_default(subscriber);
        let response = app.oneshot(Request::new(Body::empty())).await.unwrap();
        let body = axum::body::to_bytes(response.into_body(), 100).await;
        drop(guard);
        let events = std::mem::take(&mut *events.0.lock().unwrap());
        (events, body)
    }

    const OWN: [&str; 2] = ["http-request: in the action", "http-request: in the body"];

    #[tokio::test]
    async fn a_line_of_the_action_or_of_its_body_is_in_the_span_of_the_request() {
        assert_eq!(events("info").await, OWN);
    }

    #[tokio::test]
    async fn the_debug_lines_are_written_when_a_filter_asks_for_them() {
        let all = [
            "http-request: started processing request",
            OWN[0],
            "http-request: finished processing request",
            OWN[1],
            "http-request: end of stream",
        ];
        for filter in ["info,tower_http=debug", "info,[http-request]=debug"] {
            assert_eq!(events(filter).await, all, "{filter}");
        }
    }

    #[tokio::test]
    async fn a_body_that_breaks_off_is_told_of_once() {
        for filter in ["info,tower_http=debug", "info"] {
            let (events, page) = streamed(filter, vec![Ok("page"), Err("gone")]).await;
            assert!(page.is_err());
            let failures = events.iter().filter(|event| event.contains("failed"));
            let failures: Vec<_> = failures.collect();
            assert_eq!(failures, ["http-request: response failed"], "{filter}");
        }
    }
}
