//! Static Assets Embedded Middleware.
//!
//! This middleware serves static files (e.g., images, CSS, JS) from embedded
//! assets built into the binary. It also provides a fallback file to serve in
//! case a requested file is not found.
//!
//! This is particularly useful for distributing single-binary applications
//! with all assets included, eliminating the need for external asset files.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::Router as AXRouter;
use axum::{
    body::Body,
    extract::Request,
    http::{header::CACHE_CONTROL, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::{Deserialize, Serialize};

use crate::{
    app::AppContext,
    controller::{middleware::MiddlewareLayer, routing::decode},
    Result,
};

// Include the generated static assets at the module level
include!(concat!(env!("OUT_DIR"), "/generated_code/static_assets.rs"));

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
    /// Fallback page for a case when no asset exists. Useful for SPA
    /// (single page app) where routes are virtual.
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

type Files = HashMap<String, &'static [u8]>;

#[derive(Clone)]
pub struct EmbeddedAssets {
    /// The embedded files by their path in `assets/`, as `/static/image.png`.
    files: Arc<Files>,
    fallback_content: &'static [u8],
    cache_control: Option<HeaderValue>,
}

impl EmbeddedAssets {
    fn new(assets: Files, fallback_path: &str, cache_control: Option<&str>) -> Self {
        tracing::info!(
            "Initializing embedded static assets with fallback path: {}",
            fallback_path
        );

        tracing::info!("Loaded {} embedded static assets", assets.len());

        // Log what assets are available
        let available_files: Vec<String> = assets.keys().cloned().collect();
        tracing::info!("Available embedded assets: {:?}", available_files);

        // Try to get the fallback content or use a default empty bytes
        let fallback = assets.get(fallback_path).copied().unwrap_or_else(|| {
            tracing::warn!(
                "Fallback file not found in embedded assets: {}",
                fallback_path
            );

            // Generate a static fallback page
            let fallback_html = concat!(
                "<!DOCTYPE html><html><body>",
                "<h1>404 - Not Found</h1>",
                "</body></html>"
            );

            fallback_html.as_bytes()
        });

        Self {
            files: Arc::new(assets),
            fallback_content: fallback,
            cache_control: cache_control.map(|value| {
                HeaderValue::from_str(value)
                    .unwrap_or_else(|_| HeaderValue::from_static("max-age=31536000"))
            }),
        }
    }

    fn serve(&self, uri: &str) -> impl IntoResponse + use<> {
        self.files.get(uri).map_or_else(
            || {
                tracing::warn!("Static asset not found: {}, serving fallback", uri);
                Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .header("content-type", "text/html")
                    .body(Body::from(self.fallback_content))
                    .unwrap()
            },
            |content| {
                // Set appropriate content type based on file extension
                let content_type = match uri.rsplit('.').next() {
                    Some("css") => "text/css",
                    Some("js") => "application/javascript",
                    Some("html") => "text/html",
                    Some("png") => "image/png",
                    Some("jpg" | "jpeg") => "image/jpeg",
                    Some("svg") => "image/svg+xml",
                    Some("ico") => "image/x-icon",
                    Some("json") => "application/json",
                    Some("woff") => "font/woff",
                    Some("woff2") => "font/woff2",
                    Some("ttf") => "font/ttf",
                    Some("eot") => "application/vnd.ms-fontobject",
                    Some("otf") => "font/otf",
                    _ => "application/octet-stream",
                };

                tracing::debug!("Serving embedded static asset: {}", uri);
                let mut response = Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", content_type)
                    .body(Body::from(*content))
                    .unwrap();
                // Not on the fallback: the file may exist after the next deploy.
                if let Some(cache_control) = &self.cache_control {
                    let headers = response.headers_mut();
                    headers.insert(CACHE_CONTROL, cache_control.clone());
                }
                response
            },
        )
    }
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
    /// static files from embedded assets built into the binary.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        super::check_static_uri(&self.folder.uri)?;
        Ok(self.mount(app, get_embedded_static_assets()))
    }
}

impl StaticAssets {
    fn mount(&self, app: AXRouter<AppContext>, files: Files) -> AXRouter<AppContext> {
        let assets = EmbeddedAssets::new(
            files,
            &embedded_path(&self.fallback),
            self.cache_control.as_deref(),
        );
        let folder = embedded_path(&self.folder.path);
        let service = get(move |req: Request| {
            let asked = decode(req.uri().path());
            // As on disk, a folder answers with its index page.
            let index = if asked.ends_with('/') {
                "index.html"
            } else {
                ""
            };
            let file = format!("{}{asked}{index}", folder.trim_end_matches('/'));
            let assets = assets.clone();
            async move { assets.serve(&file) }
        });
        match self.folder.uri.trim_end_matches('/') {
            "" => app.fallback_service(service),
            uri => app.nest_service(uri, service),
        }
    }
}

/// The path of a file or folder as the build embeds it: `/static` for
/// `assets/static`.
fn embedded_path(path: &Path) -> String {
    let path = path.strip_prefix(".").unwrap_or(path);
    let path = path.strip_prefix("assets").unwrap_or(path);
    let parts: Vec<_> = path.iter().map(|part| part.to_string_lossy()).collect();
    format!("/{}", parts.join("/"))
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;
    use tower::ServiceExt as _;

    use super::*;

    /// What `GET {path}` answers with these files embedded.
    async fn get(uri: &str, folder: &str, path: &str) -> (StatusCode, String) {
        let config = StaticAssets {
            enable: true,
            folder: FolderConfig {
                uri: uri.to_string(),
                path: folder.into(),
            },
            ..StaticAssets::default()
        };
        let files: Files = [
            ("/static/css/app.css", "css"),
            ("/static/a b.txt", "blank"),
            ("/static/index.html", "home"),
            ("/static/404.html", "missing"),
            ("/admin/app.css", "admin"),
        ]
        .into_iter()
        .map(|(file, text)| (file.to_string(), text.as_bytes()))
        .collect();
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let app = config.mount(AXRouter::new(), files).with_state(ctx);
        let request = Request::builder().uri(path).body(Body::empty()).unwrap();
        let response = app.oneshot(request).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn the_files_of_the_folder_are_served_under_its_uri() {
        for (uri, folder, path, found) in [
            ("/static", "assets/static", "/static/css/app.css", "css"),
            ("/static", "assets/static", "/static/a%20b.txt", "blank"),
            ("/public", "assets/static", "/public/css/app.css", "css"),
            ("/public/", "./assets/static/", "/public/css/app.css", "css"),
            ("/", "assets/static", "/css/app.css", "css"),
            ("/", "assets/static", "/a%20b.txt", "blank"),
            ("/", "assets/static", "/", "home"),
            ("/", "assets", "/static/css/app.css", "css"),
            (
                "/admin/files",
                "assets/admin",
                "/admin/files/app.css",
                "admin",
            ),
        ] {
            let got = get(uri, folder, path).await;
            let expected = (StatusCode::OK, found.to_string());
            assert_eq!(got, expected, "{folder} under {uri}: {path}");
        }
    }

    #[tokio::test]
    async fn what_is_not_in_the_folder_is_not_found() {
        for (uri, folder, path) in [
            ("/public", "assets/static", "/public/none.css"),
            ("/", "assets/static", "/admin/app.css"),
            ("/", "assets/static", "/static/css/app.css"),
            ("/public", "frontend/dist", "/public/static/css/app.css"),
        ] {
            let got = get(uri, folder, path).await;
            let expected = (StatusCode::NOT_FOUND, "missing".to_string());
            assert_eq!(got, expected, "{folder} under {uri}: {path}");
        }
    }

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
