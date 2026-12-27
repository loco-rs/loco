//! HTML error pages for browsers, JSON for everyone else.
//!
//! An error a handler returns (`Error::NotFound` from
//! [`or_404`](crate::errors::OrNotFound::or_404), an
//! [`HttpError`](crate::errors::HttpError), ...) is answered with the usual
//! JSON body. When the request came from a browser and the app has a
//! template for the status, this middleware swaps that body for the
//! rendered page, Rails' `public/404.html`:
//!
//! ```text
//! assets/views/errors/404.html   <- rendered for a browser's 404
//! assets/views/errors/500.html   <- rendered for a browser's 500
//! ```
//!
//! A page is rendered only when all of these hold:
//!
//! - the response is an error from `IntoResponse for Error` (it carries
//!   [`ErrorInfo`]), or the router's own empty `404`/`405`;
//! - the request's `Accept` header lists `text/html` with a `q` above 0 and
//!   at least as high as that of `application/json` and `*/*` (so
//!   `application/json, text/html;q=0.1` still gets JSON), its path does not
//!   end in `.json`, and the
//!   [`respond_to`](super::respond_to) middleware did not mark it as JSON;
//! - the app's view engine (`ViewEngine<TeraView>`, added by the starter's
//!   `initializers/view_engine.rs`) has `errors/<status>.html`.
//!
//! The template sees `status` (a number), `code` (`"not_found"`),
//! `description` (absent for a `5xx` from an `HttpError`) and `request_id`.
//! The status is kept. If the page fails to render the JSON response is sent
//! instead, with a warning in the log (a `path(to=...)` naming a handler
//! that is not routed is the usual cause): an error page never causes a
//! second error.
//!
//! It is always in the default stack and does nothing for an app without
//! `views/errors/`. Turn it off with:
//!
//! ```yaml
//! errors:
//!   pages: false
//! ```
//!
//! # Unmatched routes
//!
//! A URL no route matches is answered by the `fallback` middleware when that
//! is on, with its own page; this middleware sees that page as a finished
//! response and leaves it alone. `fallback` is on by default outside
//! production, so in development an unmatched URL shows the fallback page
//! and only a `404` a handler returns shows `errors/404.html`. With
//! `server.middlewares.fallback.enable: false` (production's default when
//! the key is absent) the router's bare `404` reaches this middleware and
//! `errors/404.html` is rendered for it too.

use std::sync::OnceLock;

use axum::{
    body::{Body, HttpBody as _},
    extract::Request,
    http::{header, HeaderMap, HeaderValue, StatusCode},
    middleware::Next,
    response::Response,
    Router as AXRouter,
};
use futures_util::future::BoxFuture;

use crate::{
    app::AppContext,
    controller::{
        middleware::{
            format::RespondTo,
            steps::{self, Enter, Step},
            MiddlewareLayer,
        },
        views::{engines::TeraView, ViewEngine, ViewRenderer},
        ErrorInfo,
    },
    Result,
};

const X_REQUEST_ID: &str = "x-request-id";

/// The error pages middleware; see the [module docs](self).
#[derive(Debug, Clone)]
pub struct ErrorPages {
    enable: bool,
}

impl ErrorPages {
    /// On unless `errors.pages: false` is set.
    #[must_use]
    pub fn new(ctx: &AppContext) -> Self {
        Self {
            enable: ctx.config.errors.pages,
        }
    }
}

impl MiddlewareLayer for ErrorPages {
    fn name(&self) -> &'static str {
        "error_pages"
    }

    fn is_enabled(&self) -> bool {
        self.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        Ok(serde_json::json!({ "pages": self.enable }))
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        Ok(Some(Box::new(ViewCache::default())))
    }

    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

/// The view engine, taken from the request extensions the first time a
/// browser request passes and kept for the life of the router, so a request
/// does not pay for a clone of it (a deep copy for the embedded engine).
/// The non-embedded engine is an `Arc`, so debug hot reloading still sees
/// template edits through the cached copy.
#[derive(Default)]
struct ViewCache(OnceLock<TeraView>);

impl Step for ViewCache {
    fn enter(&self, req: &mut Request) -> Enter {
        if wants_html(req) {
            Enter::Around
        } else {
            Enter::Pass
        }
    }

    fn call<'a>(&'a self, req: Request, next: steps::Next<'a>) -> BoxFuture<'a, Response> {
        Box::pin(cached_error_pages(&self.0, req, next))
    }
}

async fn cached_error_pages(
    cache: &OnceLock<TeraView>,
    req: Request,
    next: steps::Next<'_>,
) -> Response {
    if cache.get().is_none()
        && let Some(ViewEngine(view)) = req.extensions().get::<ViewEngine<TeraView>>()
    {
        // Another request may have filled it meanwhile; either copy is the
        // same engine.
        let _ = cache.set(view.clone());
    }

    let res = next.run(req).await;

    match cache.get() {
        Some(view) => render_page(view, res),
        None => res,
    }
}

/// Renders `errors/<status>.html` for a browser's error response.
///
/// See the [module docs](self). Usable on its own with
/// `axum::middleware::from_fn(error_pages_middleware)`, inside the layer
/// that adds `ViewEngine<TeraView>`. Used this way it clones the view engine
/// for every request that wants HTML; the [`ErrorPages`] layer the default
/// stack installs keeps one copy instead.
pub async fn error_pages_middleware(req: Request, next: Next) -> Response {
    let view = if wants_html(&req) {
        req.extensions().get::<ViewEngine<TeraView>>().cloned()
    } else {
        None
    };

    let res = next.run(req).await;

    match view {
        Some(ViewEngine(view)) => render_page(&view, res),
        None => res,
    }
}

/// The request asks for HTML: `Accept` lists `text/html` with a non-zero
/// `q`, the path is not a `.json` one and `respond_to` did not mark it JSON.
///
/// `Accept` is read directly rather than through the format extractor,
/// which prefers `Content-Type`: a browser's form post is
/// `application/x-www-form-urlencoded` but still wants a page back.
pub(super) fn wants_html(req: &Request) -> bool {
    if req
        .uri()
        .path()
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("json"))
    {
        return false;
    }
    if matches!(req.extensions().get::<RespondTo>(), Some(RespondTo::Json)) {
        return false;
    }
    accepts_html(req.headers())
}

/// `text/html` is listed with a non-zero `q` that is at least the `q` of
/// `application/json` and of `*/*`: a client that prefers JSON (or anything)
/// over HTML gets JSON. A tie goes to HTML.
fn accepts_html(headers: &HeaderMap) -> bool {
    let mut html: Option<f32> = None;
    let mut other: f32 = 0.0;
    for (media, q) in headers
        .get_all(header::ACCEPT)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(media_range)
    {
        if media.eq_ignore_ascii_case("text/html") {
            html = Some(html.map_or(q, |h| h.max(q)));
        } else if media.eq_ignore_ascii_case("application/json") || media == "*/*" {
            other = other.max(q);
        }
    }
    html.is_some_and(|q| q > 0.0 && q >= other)
}

/// One `Accept` entry as `(media type, q)`; `q` is 1 when absent and 0 when
/// unparseable.
fn media_range(range: &str) -> (&str, f32) {
    let mut parts = range.split(';');
    let media = parts.next().unwrap_or_default().trim();
    let q = parts
        .find_map(|param| {
            let (name, value) = param.split_once('=')?;
            name.trim()
                .eq_ignore_ascii_case("q")
                .then(|| value.trim().parse::<f32>().unwrap_or(0.0))
        })
        .unwrap_or(1.0);
    (media, q)
}

/// What the response says about itself as an error, if it is one this
/// middleware answers.
fn error_info(res: &Response) -> Option<ErrorInfo> {
    let status = res.status();
    if !(status.is_client_error() || status.is_server_error()) {
        return None;
    }
    if let Some(info) = res.extensions().get::<ErrorInfo>() {
        return Some(info.clone());
    }
    // The router's own answer for an unmatched path or method (when
    // `fallback` is off) is a bare status with an empty body.
    let bare = matches!(
        status,
        StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
    ) && res.body().size_hint().exact() == Some(0);
    bare.then(|| ErrorInfo::from_status(status))
}

fn render_page(view: &TeraView, res: Response) -> Response {
    let Some(info) = error_info(&res) else {
        return res;
    };
    let template = format!("errors/{}.html", info.status.as_u16());
    if !view.has_template(&template) {
        return res;
    }

    let request_id = res
        .headers()
        .get(X_REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let context = serde_json::json!({
        "status": info.status.as_u16(),
        "code": info.code,
        "description": info.description,
        "request_id": request_id,
    });

    let html = match view.render(&template, context) {
        Ok(html) => html,
        Err(err) => {
            // A warning, not an error: the request's own error is logged
            // already, and the client still gets a valid (JSON) answer. The
            // usual cause is a `path(to=...)` for a handler that is not
            // routed, or a template that `extends` one needing more context.
            tracing::warn!(
                error.msg = crate::instrumentation::scrub::text(&err.to_string()),
                error.details = crate::instrumentation::scrub::text(&format!("{err:?}")),
                template = %template,
                "error page failed to render (check its `path(...)` calls); answering with JSON"
            );
            return res;
        }
    };

    let (mut parts, _json) = res.into_parts();
    // The new body is neither the old length nor (if `compression` ran)
    // encoded, nor the entity an `ETag` was computed for.
    for name in [
        header::CONTENT_LENGTH,
        header::CONTENT_ENCODING,
        header::ETAG,
    ] {
        parts.headers.remove(name);
    }
    parts.headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    parts.extensions.remove::<ErrorInfo>();
    Response::from_parts(parts, Body::from(html))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accept(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::ACCEPT, HeaderValue::from_str(value).unwrap());
        headers
    }

    #[test]
    fn accept_header_negotiation() {
        assert!(accepts_html(&accept(
            "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"
        )));
        assert!(accepts_html(&accept("TEXT/HTML; q=0.5")));
        assert!(!accepts_html(&accept("text/html;q=0")));
        assert!(!accepts_html(&accept("application/json")));
        assert!(!accepts_html(&accept("*/*")));
        assert!(!accepts_html(&HeaderMap::new()));
    }

    #[test]
    fn accept_header_q_values_rank_html_against_json() {
        assert!(!accepts_html(&accept("application/json, text/html;q=0.1")));
        assert!(!accepts_html(&accept("text/html;q=0.5, */*")));
        assert!(!accepts_html(&accept("text/html;q=bogus")));
        assert!(accepts_html(&accept("text/html, application/json")));
        assert!(accepts_html(&accept("application/json;q=0.9, text/html")));
        assert!(accepts_html(&accept("text/html;q=0.1, text/html")));
    }

    #[test]
    fn json_paths_and_respond_to_json_do_not_want_html() {
        let req = Request::builder()
            .uri("/posts/1.json")
            .header(header::ACCEPT, "text/html")
            .body(Body::empty())
            .unwrap();
        assert!(!wants_html(&req));

        let mut req = Request::builder()
            .uri("/posts/1")
            .header(header::ACCEPT, "text/html")
            .body(Body::empty())
            .unwrap();
        assert!(wants_html(&req));
        req.extensions_mut().insert(RespondTo::Json);
        assert!(!wants_html(&req));
    }

    #[test]
    fn bare_router_404_counts_and_a_page_with_a_body_does_not() {
        let bare = Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            error_info(&bare),
            Some(ErrorInfo::from_status(StatusCode::NOT_FOUND))
        );

        let page = Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::from("<h1>gone</h1>"))
            .unwrap();
        assert_eq!(error_info(&page), None);

        let ok = Response::builder().body(Body::empty()).unwrap();
        assert_eq!(error_info(&ok), None);
    }
}
