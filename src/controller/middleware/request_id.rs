//! Middleware to generate or ensure a unique request ID for every request.
//!
//! The request ID is stored in the `x-request-id` header, and it is either
//! generated or sanitized if already present in the request.
//!
//! This can be useful for tracking requests across services, logging, and
//! debugging.

use std::sync::Arc;

use axum::{
    extract::Request,
    http::{HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
    Router as AXRouter,
};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    app::AppContext,
    controller::middleware::{
        steps::{self, Step},
        MiddlewareLayer,
    },
    Result,
};

const X_REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");
const MAX_LEN: usize = 255;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RequestId {
    #[serde(default)]
    pub enable: bool,
}

impl MiddlewareLayer for RequestId {
    /// Returns the name of the middleware
    fn name(&self) -> &'static str {
        "request_id"
    }

    /// Returns whether the middleware is enabled or not
    fn is_enabled(&self) -> bool {
        self.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        Ok(Some(Box::new(IdentifyRequest)))
    }

    /// Applies the request ID middleware to the Axum router.
    ///
    /// This function sets up the middleware in the router and ensures that
    /// every request passing through it will have a unique or sanitized
    /// request ID.
    ///
    /// # Errors
    /// This function returns an error if the middleware cannot be applied.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

/// Wrapper struct for storing the request ID in the request's extensions.
#[derive(Debug, Clone)]
pub struct LocoRequestId(Arc<str>);

impl LocoRequestId {
    /// Retrieves the request ID as a string slice.
    #[must_use]
    pub fn get(&self) -> &str {
        &self.0
    }
}

/// Middleware function to ensure or generate a unique request ID.
///
/// This function intercepts requests, checks for the presence of the
/// `x-request-id` header, and either sanitizes its value or generates a new
/// UUID if absent. The resulting request ID is added to both the request
/// extensions and the response headers.
pub async fn request_id_middleware(mut request: Request, next: Next) -> Response {
    let id = identify(&mut request);
    let mut res = next.run(request).await;
    send_id(id, &mut res);
    res
}

struct IdentifyRequest;

impl Step for IdentifyRequest {
    fn call<'a>(&'a self, mut req: Request, next: steps::Next<'a>) -> BoxFuture<'a, Response> {
        Box::pin(async move {
            let id = identify(&mut req);
            let mut res = next.run(req).await;
            send_id(id, &mut res);
            res
        })
    }
}

/// Gives `request` its id, and returns it as the response's header.
fn identify(request: &mut Request) -> Option<HeaderValue> {
    let received = request.headers().get(X_REQUEST_ID);
    let id = make_request_id(received);
    let header = match received {
        Some(received) if received.as_bytes() == id.as_bytes() => Some(received.clone()),
        _ => HeaderValue::from_str(&id).ok(),
    };
    crate::instrumentation::request_identified(&id);
    request.extensions_mut().insert(LocoRequestId(id));
    header
}

fn send_id(id: Option<HeaderValue>, res: &mut Response) {
    if let Some(id) = id {
        res.headers_mut().insert(X_REQUEST_ID, id);
    }
}

/// Generates or sanitizes a request ID.
fn make_request_id(received: Option<&HeaderValue>) -> Arc<str> {
    // see: https://github.com/rails/rails/blob/main/actionpack/lib/action_dispatch/middleware/request_id.rb#L39
    let allowed = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'@');
    let received = received.and_then(|id| id.to_str().ok()).unwrap_or_default();
    if !received.is_empty() && received.len() <= MAX_LEN && received.bytes().all(allowed) {
        return received.into();
    }
    let mut clean = received.to_string();
    clean.retain(|c| u8::try_from(c).is_ok_and(allowed));
    clean.truncate(MAX_LEN);
    if clean.is_empty() {
        let mut text = Uuid::encode_buffer();
        return Arc::from(&*Uuid::new_v4().hyphenated().encode_lower(&mut text));
    }
    clean.into()
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;
    use insta::assert_debug_snapshot;

    use super::{identify, make_request_id, LocoRequestId, Request, X_REQUEST_ID};

    #[test]
    fn create_or_fetch_request_id() {
        let id = make_request_id(Some(&HeaderValue::from_static("foo-bar=baz")));
        assert_debug_snapshot!(id);
        let id = make_request_id(Some(&HeaderValue::from_static("")));
        assert_debug_snapshot!(id.len());
        let id = make_request_id(Some(&HeaderValue::from_static("==========")));
        assert_debug_snapshot!(id.len());
        let long_id = "x".repeat(1000);
        let id = make_request_id(Some(&HeaderValue::from_str(&long_id).unwrap()));
        assert_debug_snapshot!(id.len());
        let id = make_request_id(None);
        assert_debug_snapshot!(id.len());
    }

    #[test]
    fn an_id_is_made_or_checked_in_one_allocation() {
        let received = HeaderValue::from_static("7b0c-trace_1@edge");
        // A thread's first random number sets its generator up.
        make_request_id(None);
        for sent in [None, Some(&received)] {
            let counted = allocation_counter::measure(|| {
                make_request_id(sent);
            });
            assert_eq!(counted.count_total, 1, "{sent:?}");
        }
    }

    #[test]
    fn the_response_gets_the_id_the_request_has() {
        for (sent, cleaned) in [
            (Some("7b0c-trace_1@edge"), Some("7b0c-trace_1@edge")),
            (Some("a b=c"), Some("abc")),
            (None, None),
        ] {
            let mut request = Request::new(axum::body::Body::empty());
            if let Some(sent) = sent {
                request
                    .headers_mut()
                    .insert(X_REQUEST_ID, HeaderValue::from_static(sent));
            }
            let header = identify(&mut request).unwrap();
            let id = request.extensions().get::<LocoRequestId>().unwrap().get();
            assert_eq!(header, id);
            assert!(cleaned.is_none_or(|cleaned| cleaned == id), "{id}");
        }
    }
}
