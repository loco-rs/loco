//! Compression Middleware for Axum
//!
//! This middleware applies compression to HTTP responses to reduce the size of
//! the data being transmitted. This can improve performance by decreasing load
//! times and reducing bandwidth usage. The middleware configuration allows for
//! enabling or disabling compression based on the application settings.
//!
//! gzip is always built. Enable the `compression-full` feature for brotli,
//! deflate and zstd; the client's `Accept-Encoding` picks among
//! what is built.

use axum::{extract::Request, response::Response, Router as AXRouter};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tower_http::compression::CompressionLayer;

use crate::{
    app::AppContext,
    controller::middleware::{
        steps::{self, Next, Step},
        MiddlewareLayer,
    },
    Result,
};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Compression {
    #[serde(default)]
    pub enable: bool,
}

impl MiddlewareLayer for Compression {
    /// Returns the name of the middleware
    fn name(&self) -> &'static str {
        "compression"
    }

    /// Returns whether the middleware is enabled or not
    fn is_enabled(&self) -> bool {
        self.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        Ok(Some(Box::new(Compress(CompressionLayer::new()))))
    }

    /// Applies the Compression middleware layer to the Axum router.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

struct Compress(CompressionLayer);

impl Step for Compress {
    fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        Box::pin(steps::through(&self.0, req, next))
    }
}
