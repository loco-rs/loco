//! Powered-By Middleware
//!
//! This middleware injects an HTTP header `X-Powered-By` into the response
//! headers of every request handled by the application. The header identifies
//! the software or technology stack powering the application. It supports a
//! custom identifier string or defaults to "loco.rs" if no identifier is
//! provided.

use std::sync::OnceLock;

use axum::{
    extract::Request,
    http::header::{HeaderName, HeaderValue},
    response::Response,
    Router as AXRouter,
};
use futures_util::future::BoxFuture;

use crate::{
    app::AppContext,
    controller::middleware::{
        steps::{self, Next, Step},
        MiddlewareLayer,
    },
    Result,
};

const X_POWERED_BY: HeaderName = HeaderName::from_static("x-powered-by");

static DEFAULT_IDENT_HEADER_VALUE: OnceLock<HeaderValue> = OnceLock::new();

fn get_default_ident_header_value() -> &'static HeaderValue {
    DEFAULT_IDENT_HEADER_VALUE.get_or_init(|| HeaderValue::from_static("loco.rs"))
}

/// [`Middleware`] struct responsible for managing the identifier value for the
/// `X-Powered-By` header.
#[derive(Debug)]
pub struct Middleware {
    ident: Option<HeaderValue>,
}

/// The `X-Powered-By` layer, as `stack.remove::<PoweredBy>()` names it.
pub type PoweredBy = Middleware;

/// Creates a new instance of [`Middleware`] by cloning the [`crate::config::Config`]
/// configuration.
#[must_use]
pub fn new(ident: Option<&str>) -> Middleware {
    let ident_value = ident.map_or_else(
        || Some(get_default_ident_header_value().clone()),
        |ident| {
            if ident.is_empty() {
                None
            } else {
                match HeaderValue::from_str(ident) {
                    Ok(val) => Some(val),
                    Err(e) => {
                        tracing::info!(
                            error = format!("{}", e),
                            val = ident,
                            "could not set custom ident header"
                        );
                        Some(get_default_ident_header_value().clone())
                    }
                }
            }
        },
    );

    Middleware { ident: ident_value }
}

impl MiddlewareLayer for Middleware {
    /// Returns the name of the middleware
    fn name(&self) -> &'static str {
        "powered_by"
    }

    /// Returns whether the middleware is enabled or not
    fn is_enabled(&self) -> bool {
        self.ident.is_some()
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        self.ident.as_ref().map_or_else(
            || Ok(serde_json::json!({})),
            |ident| Ok(serde_json::json!({"ident": ident.to_str().unwrap_or_default()})),
        )
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        let ident = self.ident.clone();
        let ident = ident.unwrap_or_else(|| get_default_ident_header_value().clone());
        Ok(Some(Box::new(SendIdent(ident))))
    }

    /// Applies the middleware to the application by adding the `X-Powered-By`
    /// header to each response.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

struct SendIdent(HeaderValue);

impl Step for SendIdent {
    fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        Box::pin(async move {
            let mut response = next.run(req).await;
            response.headers_mut().insert(X_POWERED_BY, self.0.clone());
            response
        })
    }
}
