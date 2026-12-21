//! At most so many requests in a period: Rails' `rate_limit to: 10, within:
//! 3.minutes`.
//!
//! ```rust
//! use std::time::Duration;
//! use loco_rs::prelude::*;
//!
//! async fn create() -> Result<Response> {
//!     format::empty()
//! }
//!
//! Routes::new()
//!     .post("/session", create)
//!     .rate_limit(10, Duration::from_secs(180));
//! ```
//!
//! Requests are counted in `ctx.cache`, per route and client address, so on a
//! shared cache (`Redis`, `Database`) the limit holds across processes. One
//! over it gets `429 Too Many Requests`. As in Rails, a cache that cannot
//! count (none is configured, or it is down) limits nothing; each request then
//! logs an error.
//!
//! Behind a proxy the client address is the proxy's unless the `remote_ip`
//! middleware is configured.

use std::{borrow::Cow, convert::Infallible, net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    extract::{ConnectInfo, FromRequestParts, MatchedPath, Request},
    http::{header, request::Parts, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::MethodRouter,
};
use futures_util::future::BoxFuture;
use tower::{Layer, Service};

use crate::{
    app::AppContext,
    controller::{middleware::remote_ip::RemoteIP, scope, ErrorDetail},
    Error,
};

type By = Arc<dyn Fn(&Parts) -> String + Send + Sync>;
type With = Arc<dyn Fn(&Parts) -> Response + Send + Sync>;

/// A limit on the routes it is layered on. See the [module docs](self).
#[derive(Clone)]
#[must_use = "a rate limit does nothing until it is layered on a route"]
pub struct RateLimit {
    to: u32,
    within: Duration,
    by: Option<By>,
    with: Option<With>,
    name: Option<Cow<'static, str>>,
}

impl std::fmt::Debug for RateLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimit")
            .field("to", &self.to)
            .field("within", &self.within)
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl RateLimit {
    /// At most `to` requests from one address to one route in `within`.
    pub const fn new(to: u32, within: Duration) -> Self {
        Self {
            to,
            within,
            by: None,
            with: None,
            name: None,
        }
    }

    /// Counts by what `by` returns instead of by address (Rails' `by:`).
    pub fn by(mut self, by: impl Fn(&Parts) -> String + Send + Sync + 'static) -> Self {
        self.by = Some(Arc::new(by));
        self
    }

    /// Answers a request over the limit with `with` (Rails' `with:`), such as
    /// a redirect back to the form.
    pub fn with(mut self, with: impl Fn(&Parts) -> Response + Send + Sync + 'static) -> Self {
        self.with = Some(Arc::new(with));
        self
    }

    /// Tells two limits on one route apart (Rails' `name:`).
    pub fn name(mut self, name: impl Into<Cow<'static, str>>) -> Self {
        self.name = Some(name.into());
        self
    }

    async fn over(&self, parts: &mut Parts) -> bool {
        let Some(ctx) = scope::context() else {
            tracing::error!("a rate limit ran outside the app's router; nothing is counted");
            return false;
        };
        let by = match &self.by {
            Some(by) => by(parts),
            None => address(parts).await,
        };
        let route = parts
            .extensions
            .get::<MatchedPath>()
            .map_or_else(|| parts.uri.path(), MatchedPath::as_str);
        let name = self.name.as_deref().unwrap_or_default();
        let key = format!("rate-limit:{} {route}:{name}:{by}", parts.method);
        match ctx.cache.increment_with_expiry(&key, 1, self.within).await {
            Ok(count) => count > i64::from(self.to),
            Err(err) => {
                tracing::error!(
                    error = %err,
                    route,
                    "the rate limit is not enforced: the cache cannot count"
                );
                false
            }
        }
    }

    fn refuse(&self, parts: &Parts) -> Response {
        if let Some(with) = &self.with {
            return with(parts);
        }
        let mut res = Error::CustomError(
            StatusCode::TOO_MANY_REQUESTS,
            ErrorDetail::new("too_many_requests", "Try again later."),
        )
        .into_response();
        // When the window opened is not known here; it is over by then.
        res.headers_mut().insert(
            header::RETRY_AFTER,
            HeaderValue::from(self.within.as_secs().max(1)),
        );
        res
    }
}

async fn address(parts: &mut Parts) -> String {
    let remote = match RemoteIP::from_request_parts(parts, &()).await {
        Ok(RemoteIP::Forwarded(ip) | RemoteIP::Socket(ip)) => Some(ip),
        Ok(RemoteIP::None) | Err(_) => None,
    };
    remote
        .or_else(|| {
            parts
                .extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|ConnectInfo(addr)| addr.ip())
        })
        .map(|ip| ip.to_string())
        .unwrap_or_default()
}

impl<S> Layer<S> for RateLimit {
    type Service = RateLimited<S>;

    fn layer(&self, inner: S) -> Self::Service {
        RateLimited {
            inner,
            limit: self.clone(),
        }
    }
}

/// The service of [`RateLimit`].
#[derive(Debug, Clone)]
pub struct RateLimited<S> {
    inner: S,
    limit: RateLimit,
}

impl<S> Service<Request> for RateLimited<S>
where
    S: Service<Request, Error = Infallible> + Clone + Send + 'static,
    S::Response: IntoResponse,
    S::Future: Send,
{
    type Response = Response;
    type Error = Infallible;
    type Future = BoxFuture<'static, Result<Response, Infallible>>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Infallible>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Request) -> Self::Future {
        // The clone that was polled ready is the one that is called.
        let fresh = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, fresh);
        let limit = self.limit.clone();
        Box::pin(async move {
            let (mut parts, body) = req.into_parts();
            if limit.over(&mut parts).await {
                return Ok(limit.refuse(&parts));
            }
            inner
                .call(Request::from_parts(parts, body))
                .await
                .map(IntoResponse::into_response)
        })
    }
}

/// `.rate_limit(..)` on a route: `post(create).rate_limit(10, ..)`.
pub trait RateLimitExt {
    /// Answers `429` to the requests over `to` from one address in `within`.
    #[must_use]
    fn rate_limit(self, to: u32, within: Duration) -> Self;
}

impl RateLimitExt for MethodRouter<AppContext> {
    fn rate_limit(self, to: u32, within: Duration) -> Self {
        self.layer(RateLimit::new(to, within))
    }
}

#[cfg(all(test, loco_db))]
mod tests {
    use axum::{body::Body, http::Method, routing::post, Router};
    use tower::ServiceExt;

    use super::*;
    use crate::{
        clock::Clock,
        controller::{AppRoutes, Routes},
        tests_cfg::{self, db::AppHook},
    };

    async fn ok() -> &'static str {
        "ok"
    }

    async fn app(counts: bool, routes: Routes) -> (Router, Clock) {
        let mut ctx = tests_cfg::app::get_app_context().await;
        if !counts {
            ctx.cache = Arc::new(crate::cache::Cache::new(crate::cache::drivers::null::new()));
        }
        let clock = ctx.clock.clone();
        let app = AppRoutes::empty()
            .add_route(routes)
            .to_router::<AppHook>(ctx, Router::new())
            .unwrap();
        (app, clock)
    }

    async fn send(app: &Router, method: Method, path: &str, ip: &str) -> StatusCode {
        let mut req = Request::builder()
            .method(method)
            .uri(path)
            .header("x-user", ip)
            .body(Body::empty())
            .unwrap();
        let addr: SocketAddr = format!("{ip}:1234").parse().unwrap();
        req.extensions_mut().insert(ConnectInfo(addr));
        app.clone().oneshot(req).await.unwrap().status()
    }

    const PERIOD: Duration = Duration::from_secs(180);
    const LIMITED: StatusCode = StatusCode::TOO_MANY_REQUESTS;

    #[tokio::test]
    async fn requests_over_the_limit_wait_for_the_next_period() {
        let routes = Routes::new()
            .get("/session", ok)
            .post("/session", ok)
            .rate_limit(2, PERIOD)
            .add("/other", post(ok).rate_limit(2, PERIOD));
        let (app, clock) = app(true, routes).await;
        let create = |ip| send(&app, Method::POST, "/session", ip);
        for want in [StatusCode::OK, StatusCode::OK, LIMITED, LIMITED] {
            assert_eq!(create("10.0.0.1").await, want);
        }
        // Another address, another route and the unlimited one still answer.
        assert_eq!(create("10.0.0.2").await, StatusCode::OK);
        assert_eq!(
            send(&app, Method::POST, "/other", "10.0.0.1").await,
            StatusCode::OK
        );
        for _ in 0..4 {
            assert_eq!(
                send(&app, Method::GET, "/session", "10.0.0.1").await,
                StatusCode::OK
            );
        }
        clock.travel(chrono::Duration::seconds(181));
        assert_eq!(create("10.0.0.1").await, StatusCode::OK);
    }

    #[tokio::test]
    async fn what_is_counted_and_answered_can_be_chosen() {
        let limit = RateLimit::new(1, PERIOD)
            .name("everyone")
            .by(|_| "all".to_string())
            .with(|_| StatusCode::IM_A_TEAPOT.into_response());
        let (app, _) = app(true, Routes::new().post("/", ok).rate_limit_with(limit)).await;
        assert_eq!(
            send(&app, Method::POST, "/", "10.0.0.1").await,
            StatusCode::OK
        );
        assert_eq!(
            send(&app, Method::POST, "/", "10.0.0.2").await,
            StatusCode::IM_A_TEAPOT
        );
    }

    #[tokio::test]
    async fn a_cache_that_cannot_count_limits_nothing() {
        let (app, _) = app(false, Routes::new().post("/", ok).rate_limit(1, PERIOD)).await;
        for _ in 0..3 {
            assert_eq!(
                send(&app, Method::POST, "/", "10.0.0.1").await,
                StatusCode::OK
            );
        }
    }
}
