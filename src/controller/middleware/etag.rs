//! `ETag` Middleware for Caching Requests
//!
//! This middleware implements the [ETag](https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers/ETag)
//! HTTP header for caching responses in Axum. `ETags` are used to validate
//! cache entries by comparing a client's stored `ETag` with the one generated
//! by the server. If the `ETags` match, a `304 Not Modified` response is sent,
//! avoiding the need to resend the full content.

use axum::{
    body::Body,
    extract::Request,
    http::{
        header::{
            CACHE_CONTROL, CONTENT_LOCATION, DATE, ETAG, EXPIRES, IF_NONE_MATCH, SET_COOKIE, VARY,
        },
        HeaderValue, StatusCode,
    },
    response::Response,
    Router as AXRouter,
};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::{
    app::AppContext,
    controller::middleware::{
        steps::{self, Enter, Next, Step},
        MiddlewareLayer,
    },
    Result,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Etag {
    #[serde(default)]
    pub enable: bool,
}

impl MiddlewareLayer for Etag {
    /// Returns the name of the middleware
    fn name(&self) -> &'static str {
        "etag"
    }

    /// Returns whether the middleware is enabled or not
    fn is_enabled(&self) -> bool {
        self.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        Ok(Some(Box::new(AnswerNotModified)))
    }

    /// Applies the `ETag` middleware to the application router.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

struct AnswerNotModified;

impl Step for AnswerNotModified {
    fn enter(&self, req: &mut Request) -> Enter {
        if req.headers().contains_key(IF_NONE_MATCH) {
            Enter::Around
        } else {
            Enter::Pass
        }
    }

    fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        let Some(ifnm) = req.headers().get(IF_NONE_MATCH).cloned() else {
            return next.run(req);
        };
        Box::pin(async move { not_modified(&ifnm, next.run(req).await) })
    }
}

/// `response`, or a `304` when the request named its `ETag`.
fn not_modified(ifnm: &HeaderValue, response: Response) -> Response {
    if response.headers().get(ETAG) == Some(ifnm) {
        // RFC 7232 §4.1: a 304 response must carry the header fields that a
        // 200 would have sent for cache validation. Re-emit the validator and
        // freshness headers from the inner response rather than dropping them.
        let mut builder = Response::builder().status(StatusCode::NOT_MODIFIED);
        if let Some(headers) = builder.headers_mut() {
            for name in [ETAG, CACHE_CONTROL, VARY, EXPIRES, DATE, CONTENT_LOCATION] {
                if let Some(value) = response.headers().get(&name) {
                    headers.insert(name, value.clone());
                }
            }
            // Cookies are not part of the representation: a session or
            // remember-me rotation rides on this response too, and losing
            // it would leave the browser holding a stale token.
            for value in response.headers().get_all(SET_COOKIE) {
                headers.append(SET_COOKIE, value.clone());
            }
            // A 304 that sets a cookie must not sit in a shared cache.
            if headers.contains_key(SET_COOKIE) {
                let kept = headers
                    .get(CACHE_CONTROL)
                    .and_then(|v| v.to_str().ok())
                    .map(str::to_ascii_lowercase);
                let private = kept
                    .as_deref()
                    .is_some_and(|v| v.contains("private") || v.contains("no-store"));
                if !private {
                    let value =
                        kept.map_or_else(|| "private".to_string(), |v| format!("{v}, private"));
                    if let Ok(value) = value.parse() {
                        headers.insert(CACHE_CONTROL, value);
                    }
                }
            }
        }
        return builder.body(Body::empty()).unwrap();
    }
    response
}
