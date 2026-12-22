//! Inertia responses: server-side routing with a client-side page.
//!
//! A handler takes [`Inertia`], names the page component and hands it props.
//! A visit from the browser gets a small HTML shell carrying the page as
//! JSON; a visit from the Inertia client (`X-Inertia: true`) gets the JSON
//! alone, per the [Inertia protocol](https://inertiajs.com/the-protocol).
//!
//! ```rust,ignore
//! pub async fn show(inertia: Inertia, Path(id): Path<i64>) -> Result<Response> {
//!     let post = Post::published().find(id).await?;
//!     inertia.render("Posts/Show", PostView::new(&post))
//! }
//! ```
//!
//! What the protocol asks of the server, and where it is done:
//!
//! - **Version.** A `GET` whose `X-Inertia-Version` is not the app's current
//!   version answers `409` with `X-Inertia-Location`, so the client reloads
//!   the page with the new assets. The extractor does this before the handler
//!   runs. Set the version with [`InertiaConfig`].
//! - **Partial reloads.** A request naming this component in
//!   `X-Inertia-Partial-Component` gets only the props in
//!   `X-Inertia-Partial-Data`, without those in `X-Inertia-Partial-Except`.
//! - **Redirects.** [`Inertia::redirect`] answers `303` to a `PUT`, `PATCH` or
//!   `DELETE` so the client follows with a `GET`, and `302` otherwise.
//!   [`Inertia::location`] sends the client to an address outside the app.
//!
//! Register an [`InertiaConfig`] in `Hooks::after_context` to set the version
//! or the HTML shell; without one the version is empty and the shell is a
//! bare page.

use std::sync::Arc;

use axum::{
    extract::{FromRef, FromRequestParts},
    http::{header, request::Parts, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::{app::SharedStore, Error, Result};

/// Request header: the request comes from the Inertia client.
pub const X_INERTIA: &str = "x-inertia";
/// Request header: the asset version the client has.
pub const X_INERTIA_VERSION: &str = "x-inertia-version";
/// Request header: the component a partial reload is for.
pub const X_INERTIA_PARTIAL_COMPONENT: &str = "x-inertia-partial-component";
/// Request header: the props a partial reload asks for.
pub const X_INERTIA_PARTIAL_DATA: &str = "x-inertia-partial-data";
/// Request header: the props a partial reload leaves out.
pub const X_INERTIA_PARTIAL_EXCEPT: &str = "x-inertia-partial-except";
/// Response header: a client-side visit to an address the client must load
/// itself.
pub const X_INERTIA_LOCATION: &str = "x-inertia-location";

/// The placeholder in the HTML shell that becomes the page element.
pub const PLACEHOLDER: &str = "@inertia";

const DEFAULT_SHELL: &str = "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n</head>\n\
<body>\n@inertia\n</body>\n</html>\n";

/// The app's Inertia settings, registered in
/// [`Hooks::after_context`](crate::app::Hooks::after_context):
///
/// ```rust,ignore
/// ctx.shared_store.insert(
///     InertiaConfig::new("v1").shell(include_str!("../../frontend/index.html")),
/// );
/// ```
#[derive(Debug, Clone)]
pub struct InertiaConfig {
    version: String,
    shell: String,
}

impl InertiaConfig {
    /// A config whose asset version is `version`, with the default shell.
    /// Use something that changes when the built assets do, such as a hash.
    #[must_use]
    pub fn new(version: impl Into<String>) -> Self {
        Self {
            version: version.into(),
            shell: DEFAULT_SHELL.to_string(),
        }
    }

    /// The HTML a browser visit gets. [`PLACEHOLDER`] (`@inertia`) is replaced
    /// by the page element; a shell without it gets the element before
    /// `</body>`.
    #[must_use]
    pub fn shell(mut self, shell: impl Into<String>) -> Self {
        self.shell = shell.into();
        self
    }
}

impl Default for InertiaConfig {
    fn default() -> Self {
        Self::new("")
    }
}

/// Inertia for one request. Take it as a handler argument.
#[derive(Debug, Clone)]
pub struct Inertia {
    config: Arc<InertiaConfig>,
    method: Method,
    url: String,
    is_visit: bool,
    partial_component: Option<String>,
    only: Vec<String>,
    except: Vec<String>,
    shared: Map<String, Value>,
}

impl Inertia {
    /// Props every page of this request carries, besides its own (Rails'
    /// `inertia_share`). The page's own props win a clash.
    #[must_use]
    pub fn share(mut self, key: &str, value: impl Serialize) -> Self {
        let value = serde_json::to_value(value).unwrap_or(Value::Null);
        self.shared.insert(key.to_string(), value);
        self
    }

    /// Whether the request comes from the Inertia client rather than a
    /// browser visit.
    #[must_use]
    pub const fn is_inertia(&self) -> bool {
        self.is_visit
    }

    /// The page `component` with `props`, which must serialize to a JSON
    /// object (a view struct).
    ///
    /// # Errors
    ///
    /// When the props do not serialize, or serialize to something other than
    /// an object.
    pub fn render(&self, component: &str, props: impl Serialize) -> Result<Response> {
        let page = self.page(component, props)?;
        if self.is_visit {
            let mut res = (StatusCode::OK, axum::Json(page)).into_response();
            let headers = res.headers_mut();
            headers.insert(X_INERTIA, HeaderValue::from_static("true"));
            headers.insert(header::VARY, HeaderValue::from_static(X_INERTIA));
            return Ok(res);
        }
        let html = self.html(&page)?;
        let mut res = (StatusCode::OK, axum::response::Html(html)).into_response();
        res.headers_mut()
            .insert(header::VARY, HeaderValue::from_static(X_INERTIA));
        Ok(res)
    }

    /// The page object of the protocol: `component`, `props`, `url` and
    /// `version`, with a partial reload applied to the props.
    ///
    /// # Errors
    ///
    /// As [`Inertia::render`].
    pub fn page(&self, component: &str, props: impl Serialize) -> Result<Value> {
        let Value::Object(own) = serde_json::to_value(props)? else {
            return Err(Error::Message(format!(
                "props of page `{component}` must serialize to a JSON object"
            )));
        };
        let mut merged = self.shared.clone();
        merged.extend(own);
        if self.partial_component.as_deref() == Some(component) {
            if !self.only.is_empty() {
                merged.retain(|key, _| self.only.contains(key));
            }
            merged.retain(|key, _| !self.except.contains(key));
        }
        Ok(json!({
            "component": component,
            "props": merged,
            "url": self.url,
            "version": self.config.version,
        }))
    }

    /// Send the client to `to`, inside the app: `303` after a `PUT`, `PATCH`
    /// or `DELETE` (the client then follows with a `GET`), `302` otherwise.
    ///
    /// # Errors
    ///
    /// When `to` is not a valid header value.
    pub fn redirect(&self, to: &str) -> Result<Response> {
        let status = if matches!(self.method, Method::PUT | Method::PATCH | Method::DELETE) {
            StatusCode::SEE_OTHER
        } else {
            StatusCode::FOUND
        };
        let location = HeaderValue::try_from(to).map_err(|err| Error::Message(err.to_string()))?;
        let mut res = status.into_response();
        res.headers_mut().insert(header::LOCATION, location);
        Ok(res)
    }

    /// Send the client to an address it must load itself, such as another
    /// site: `409` with `X-Inertia-Location` for the Inertia client, a plain
    /// redirect for a browser.
    ///
    /// # Errors
    ///
    /// When `to` is not a valid header value.
    pub fn location(&self, to: &str) -> Result<Response> {
        if !self.is_visit {
            return self.redirect(to);
        }
        let location = HeaderValue::try_from(to).map_err(|err| Error::Message(err.to_string()))?;
        let mut res = StatusCode::CONFLICT.into_response();
        res.headers_mut().insert(X_INERTIA_LOCATION, location);
        Ok(res)
    }

    fn html(&self, page: &Value) -> Result<String> {
        let data = escape(&serde_json::to_string(page)?);
        let element = format!(r#"<div id="app" data-page="{data}"></div>"#);
        let shell = &self.config.shell;
        Ok(if shell.contains(PLACEHOLDER) {
            shell.replacen(PLACEHOLDER, &element, 1)
        } else if let Some(at) = shell.rfind("</body>") {
            format!("{}{element}\n{}", &shell[..at], &shell[at..])
        } else {
            format!("{shell}{element}")
        })
    }
}

/// Escape for a double-quoted HTML attribute.
fn escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn list(headers: &HeaderMap, name: &str) -> Vec<String> {
    header_str(headers, name)
        .map(|v| {
            v.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

impl<S> FromRequestParts<S> for Inertia
where
    Arc<SharedStore>: FromRef<S>,
    S: Send + Sync,
{
    /// A response: a stale asset version answers `409` before the handler
    /// runs.
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let store = Arc::<SharedStore>::from_ref(state);
        let config = Arc::new(store.get::<InertiaConfig>().unwrap_or_default());
        let headers = &parts.headers;
        let inertia =
            header_str(headers, X_INERTIA).is_some_and(|v| v.eq_ignore_ascii_case("true"));
        let url = parts
            .uri
            .path_and_query()
            .map_or_else(|| parts.uri.path().to_string(), ToString::to_string);

        if inertia && parts.method == Method::GET {
            let sent = header_str(headers, X_INERTIA_VERSION).unwrap_or_default();
            if sent != config.version {
                let mut res = StatusCode::CONFLICT.into_response();
                if let Ok(location) = HeaderValue::try_from(url.as_str()) {
                    res.headers_mut().insert(X_INERTIA_LOCATION, location);
                }
                return Err(res);
            }
        }

        Ok(Self {
            config,
            method: parts.method.clone(),
            url,
            is_visit: inertia,
            partial_component: header_str(headers, X_INERTIA_PARTIAL_COMPONENT).map(str::to_string),
            only: list(headers, X_INERTIA_PARTIAL_DATA),
            except: list(headers, X_INERTIA_PARTIAL_EXCEPT),
            shared: Map::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, routing::get, Router};
    use tower::ServiceExt;

    use super::*;

    #[derive(Serialize)]
    struct PostView {
        id: i64,
        title: String,
    }

    async fn show(inertia: Inertia) -> Result<Response> {
        let inertia = inertia.share("flash", "saved");
        inertia.render(
            "Posts/Show",
            PostView {
                id: 7,
                title: "<b>\"Hi\" & 'bye'</b>".into(),
            },
        )
    }

    async fn update(inertia: Inertia) -> Result<Response> {
        inertia.redirect("/posts/7")
    }

    async fn away(inertia: Inertia) -> Result<Response> {
        inertia.location("https://example.com/")
    }

    fn app(config: Option<InertiaConfig>) -> Router {
        let store = Arc::new(SharedStore::default());
        if let Some(config) = config {
            store.insert(config);
        }
        Router::new()
            .route("/posts/7", get(show).put(update))
            .route("/away", get(away))
            .with_state(store)
    }

    async fn send(app: &Router, req: Request<Body>) -> (StatusCode, HeaderMap, String) {
        let res = app.clone().oneshot(req).await.unwrap();
        let (parts, body) = res.into_parts();
        let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        (
            parts.status,
            parts.headers,
            String::from_utf8_lossy(&body).into_owned(),
        )
    }

    fn visit(method: &str, uri: &str) -> axum::http::request::Builder {
        Request::builder()
            .method(method)
            .uri(uri)
            .header(X_INERTIA, "true")
            .header(X_INERTIA_VERSION, "v1")
    }

    #[tokio::test]
    async fn a_browser_visit_gets_the_shell_with_the_page_escaped_in_it() {
        let app = app(Some(InertiaConfig::new("v1")));
        let (status, headers, body) = send(
            &app,
            Request::get("/posts/7?tab=a").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers[header::VARY], "x-inertia");
        assert!(body.contains(r#"<div id="app" data-page=""#));
        assert!(body.contains("&quot;component&quot;:&quot;Posts/Show&quot;"));
        assert!(body.contains("&lt;b&gt;"));
        assert!(!body.contains("<b>"));
        assert!(body.contains("&#39;bye&#39;"));
    }

    #[tokio::test]
    async fn an_inertia_visit_gets_the_page_as_json() {
        let app = app(Some(InertiaConfig::new("v1")));
        let (status, headers, body) = send(
            &app,
            visit("GET", "/posts/7?tab=a").body(Body::empty()).unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers[X_INERTIA], "true");
        assert_eq!(headers[header::VARY], "x-inertia");
        let page: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(page["component"], "Posts/Show");
        assert_eq!(page["url"], "/posts/7?tab=a");
        assert_eq!(page["version"], "v1");
        assert_eq!(page["props"]["id"], 7);
        assert_eq!(page["props"]["flash"], "saved");
    }

    #[tokio::test]
    async fn a_stale_version_on_a_get_asks_the_client_to_reload() {
        let app = app(Some(InertiaConfig::new("v2")));
        let (status, headers, _) =
            send(&app, visit("GET", "/posts/7").body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(headers[X_INERTIA_LOCATION], "/posts/7");
    }

    #[tokio::test]
    async fn a_partial_reload_keeps_only_the_props_asked_for() {
        let app = app(Some(InertiaConfig::new("v1")));
        let req = visit("GET", "/posts/7")
            .header(X_INERTIA_PARTIAL_COMPONENT, "Posts/Show")
            .header(X_INERTIA_PARTIAL_DATA, "title, flash")
            .header(X_INERTIA_PARTIAL_EXCEPT, "flash")
            .body(Body::empty())
            .unwrap();
        let (_, _, body) = send(&app, req).await;
        let page: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(page["props"].as_object().unwrap().len(), 1);
        assert!(page["props"]["title"].is_string());
    }

    #[tokio::test]
    async fn a_partial_reload_of_another_component_is_a_full_visit() {
        let app = app(Some(InertiaConfig::new("v1")));
        let req = visit("GET", "/posts/7")
            .header(X_INERTIA_PARTIAL_COMPONENT, "Posts/Index")
            .header(X_INERTIA_PARTIAL_DATA, "title")
            .body(Body::empty())
            .unwrap();
        let (_, _, body) = send(&app, req).await;
        let page: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(page["props"].as_object().unwrap().len(), 3);
    }

    #[tokio::test]
    async fn a_redirect_after_put_is_a_303_and_after_get_a_302() {
        let app = app(Some(InertiaConfig::new("v1")));
        let (status, headers, _) =
            send(&app, visit("PUT", "/posts/7").body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(headers[header::LOCATION], "/posts/7");

        let router = Router::new()
            .route(
                "/go",
                get(|inertia: Inertia| async move { inertia.redirect("/posts/7") }),
            )
            .with_state(Arc::new(SharedStore::default()));
        let (status, _, _) = send(&router, Request::get("/go").body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::FOUND);
    }

    #[tokio::test]
    async fn an_outside_location_is_a_409_for_the_client_and_a_redirect_for_a_browser() {
        let app = app(Some(InertiaConfig::new("v1")));
        let (status, headers, _) =
            send(&app, visit("GET", "/away").body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(headers[X_INERTIA_LOCATION], "https://example.com/");

        let (status, headers, _) =
            send(&app, Request::get("/away").body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::FOUND);
        assert_eq!(headers[header::LOCATION], "https://example.com/");
    }

    #[tokio::test]
    async fn the_shell_takes_the_page_at_the_placeholder_or_before_body_end() {
        let with = app(Some(
            InertiaConfig::new("v1").shell("<main>@inertia</main>"),
        ));
        let (_, _, body) = send(&with, Request::get("/posts/7").body(Body::empty()).unwrap()).await;
        assert!(body.starts_with(r#"<main><div id="app""#));

        let without = app(Some(InertiaConfig::new("v1").shell("<body>x</body>")));
        let (_, _, body) = send(
            &without,
            Request::get("/posts/7").body(Body::empty()).unwrap(),
        )
        .await;
        assert!(body.starts_with("<body>x<div id=\"app\""));
        assert!(body.ends_with("</body>"));
    }

    #[test]
    fn props_that_are_not_an_object_are_an_error() {
        let inertia = Inertia {
            config: Arc::new(InertiaConfig::default()),
            method: Method::GET,
            url: "/".into(),
            is_visit: true,
            partial_component: None,
            only: vec![],
            except: vec![],
            shared: Map::new(),
        };
        assert!(inertia.page("Home", vec![1, 2]).is_err());
    }
}
