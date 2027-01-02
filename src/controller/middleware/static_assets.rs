//! Static Assets Middleware.
//!
//! This middleware serves static files (e.g., images, CSS, JS) from a specified
//! folder to the client. It also allows configuration of a fallback file to
//! serve in case a requested file is not found. Additionally, it can serve
//! precompressed files if enabled via the configuration.
//!
//! The middleware checks if the specified folder and fallback file exist, and
//! if either is missing, it returns an error. If the files exist, the
//! middleware is added to the router to serve static files.

use std::{convert::Infallible, path::PathBuf};

use axum::body::Body;
use axum::extract::Request;
use axum::http::header::{
    HeaderValue, CACHE_CONTROL, IF_MATCH, IF_MODIFIED_SINCE, IF_NONE_MATCH, IF_UNMODIFIED_SINCE,
    RANGE,
};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Router as AXRouter;
use serde::{Deserialize, Serialize};
use tower::{service_fn, ServiceExt};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeaderLayer;

use super::spa;
use crate::{app::AppContext, controller::middleware::MiddlewareLayer, Error, Result};

/// Static asset middleware configuration
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct StaticAssets {
    #[serde(default)]
    pub enable: bool,
    /// Check that assets must exist on disk
    #[serde(default = "default_must_exist")]
    pub must_exist: bool,
    /// Assets location
    #[serde(default = "default_folder_config")]
    pub folder: FolderConfig,
    /// Page for a file that does not exist, sent with `404`. When it is an
    /// `index.html`, a path without a file extension gets it with `200`: a
    /// single-page app's route.
    #[serde(default = "default_fallback")]
    pub fallback: PathBuf,
    /// Enable `precompressed_gzip`
    #[serde(default = "default_precompressed")]
    pub precompressed: bool,
    /// Cache control header value for static assets (e.g., "max-age=31536000")
    pub cache_control: Option<String>,
}

impl Default for StaticAssets {
    fn default() -> Self {
        super::defaults()
    }
}

fn default_must_exist() -> bool {
    true
}

fn default_precompressed() -> bool {
    false
}

/// Marks the answer to a request for a file that is not there, also when it is
/// the app shell with status 200.
#[derive(Clone, Copy)]
struct IsFallback;

fn default_fallback() -> PathBuf {
    PathBuf::from("assets").join("static").join("404.html")
}

fn default_folder_config() -> FolderConfig {
    FolderConfig {
        uri: "/static".to_string(),
        path: PathBuf::from("assets/static"),
    }
}

#[derive(Default, Debug, Clone, Deserialize, Serialize)]
pub struct FolderConfig {
    /// Uri for the assets
    pub uri: String,
    /// Path for the assets
    pub path: PathBuf,
}

// Implement the MiddlewareTrait for your Middleware struct
impl MiddlewareLayer for StaticAssets {
    /// Returns the name of the middleware.
    fn name(&self) -> &'static str {
        "static"
    }

    /// Checks if the static assets middleware is enabled.
    fn is_enabled(&self) -> bool {
        self.enable
    }

    fn adds_no_action(&self) -> bool {
        true
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    /// Applies the static assets middleware to the application router.
    ///
    /// This method wraps the provided [`AXRouter`] with a service to serve
    /// static files from the folder specified in the configuration. It will
    /// serve a fallback file if the requested file is not found, and can
    /// also serve precompressed (gzip) files if enabled.
    ///
    /// Before applying, it checks if the folder and fallback file exist. If
    /// either is missing, it returns an error.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        if self.must_exist && (!&self.folder.path.exists() || !&self.fallback.exists()) {
            return Err(Error::Message(format!(
                "one of the static path are not found, Folder `{}` fallback: `{}`",
                self.folder.path.display(),
                self.fallback.display(),
            )));
        }

        super::check_static_uri(&self.folder.uri)?;

        // The page for a missing file is a 404, except an app shell
        // (`index.html`) standing in for a client-side route.
        let shell = self.fallback.file_name().is_some_and(|f| f == "index.html");
        let page = ServeFile::new(&self.fallback);
        let missing = service_fn(move |mut req: Request| {
            let page = page.clone();
            async move {
                // Those are about the file that was asked for.
                for name in [
                    IF_MODIFIED_SINCE,
                    IF_UNMODIFIED_SINCE,
                    IF_NONE_MATCH,
                    IF_MATCH,
                    RANGE,
                ] {
                    req.headers_mut().remove(name);
                }
                let is_route = shell && spa::is_client_route(req.uri().path());
                let mut res = page.oneshot(req).await?;
                if !is_route && res.status() == StatusCode::OK {
                    *res.status_mut() = StatusCode::NOT_FOUND;
                }
                res.extensions_mut().insert(IsFallback);
                Ok::<_, Infallible>(res)
            }
        });
        let mut serve_dir = ServeDir::new(&self.folder.path);
        if self.precompressed {
            serve_dir = serve_dir.precompressed_gzip();
        }
        let base_service = service_fn(move |req: Request| {
            let (mut files, missing) = (serve_dir.clone(), missing.clone());
            async move {
                let (parts, body) = req.into_parts();
                let again = Request::from_parts(parts.clone(), Body::empty());
                let res = spa::find(&mut files, Request::from_parts(parts, body)).await;
                if res.status() == StatusCode::NOT_FOUND {
                    return missing
                        .oneshot(again)
                        .await
                        .map(IntoResponse::into_response);
                }
                Ok(res)
            }
        });

        // Create static service with cache control if configured
        let static_service = if let Some(cache_control) = &self.cache_control {
            let cache_control = HeaderValue::from_str(cache_control)
                .unwrap_or_else(|_| HeaderValue::from_static("max-age=31536000"));
            // A missing file is not cached: it may exist after the next deploy.
            let cache_header_layer =
                SetResponseHeaderLayer::overriding(CACHE_CONTROL, move |res: &Response| {
                    (!res.status().is_client_error()
                        && !res.status().is_server_error()
                        && res.extensions().get::<IsFallback>().is_none())
                    .then(|| cache_control.clone())
                });

            // Create a router with the cache control layer applied to the static service
            AXRouter::new()
                .fallback_service(base_service)
                .layer(cache_header_layer)
        } else {
            AXRouter::new().fallback_service(base_service)
        };

        if &self.folder.uri == "/" {
            Ok(app.fallback_service(static_service))
        } else {
            Ok(app.nest_service(&self.folder.uri, static_service))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_uri_without_a_leading_slash_is_an_error() {
        let mut assets = StaticAssets {
            must_exist: false,
            ..StaticAssets::default()
        };
        for (uri, fine) in [("static", false), ("", false), ("/static", true)] {
            assets.folder.uri = uri.to_string();
            let applied = assets.apply(AXRouter::new());
            assert_eq!(applied.is_ok(), fine, "{uri}");
            if let Err(error) = applied {
                assert!(error.to_string().contains("static.folder.uri"), "{error}");
            }
        }
    }
}
