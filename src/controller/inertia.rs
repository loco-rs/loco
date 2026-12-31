//! Inertia responses: server-side routing with a client-side page.
//!
//! A handler takes [`Inertia`], names the page component and hands it props.
//! A visit from the browser gets a small HTML shell carrying the page as
//! JSON; a visit from the Inertia client (`X-Inertia: true`) gets the JSON
//! alone, per the [Inertia protocol](https://inertiajs.com/the-protocol) as
//! the version 3 client speaks it.
//!
//! ```rust,ignore (needs an app)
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
//!   `user.name` names a prop inside another. The `errors` prop is always
//!   there. The handler runs as usual: only the response is smaller.
//! - **Validation errors.** The `errors` prop is what the previous request
//!   flashed with `Invalid::flash_errors` or `Session::flash_errors`, as
//!   `{ field: first message }`, or `{}`. Messages from `Session::flash` are
//!   the page's `flash`. Both need the `auth` feature and `auth.session`.
//! - **Redirects.** [`Inertia::redirect`] answers `303` to a `PUT`, `PATCH` or
//!   `DELETE` so the client follows with a `GET`, and `302` otherwise.
//!   [`Inertia::location`] sends the client to an address outside the app.
//! - **CSRF.** `forgery_protection` works with the client as it is. In `token`
//!   mode a page also sets the `XSRF-TOKEN` cookie, which the client sends
//!   back as `X-XSRF-TOKEN`.
//!
//! Register an [`InertiaConfig`] in `Hooks::after_context` to say where the
//! built frontend is; without one the version is empty and the shell is a
//! bare page.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    sync::Arc,
};

use axum::{
    extract::{FromRef, FromRequestParts, OriginalUri},
    http::{header, request::Parts, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::{app::SharedStore, Error, Result};

/// Request header: the request comes from the Inertia client.
pub const X_INERTIA: &str = "x-inertia";
/// Request header: the asset version the client has. Also on the `409` that
/// asks the client to reload, with the version the server has.
pub const X_INERTIA_VERSION: &str = "x-inertia-version";
/// Request header: the component a partial reload is for.
pub const X_INERTIA_PARTIAL_COMPONENT: &str = "x-inertia-partial-component";
/// Request header: the props a partial reload asks for.
pub const X_INERTIA_PARTIAL_DATA: &str = "x-inertia-partial-data";
/// Request header: the props a partial reload leaves out.
pub const X_INERTIA_PARTIAL_EXCEPT: &str = "x-inertia-partial-except";
/// Request header: the name the page wants its validation errors under.
pub const X_INERTIA_ERROR_BAG: &str = "x-inertia-error-bag";
/// Response header: a page of this app the client must visit, when a plain
/// redirect cannot carry the address (it has a `#fragment`).
pub const X_INERTIA_REDIRECT: &str = "x-inertia-redirect";
/// Response header: a client-side visit to an address the client must load
/// itself.
pub const X_INERTIA_LOCATION: &str = "x-inertia-location";

/// The placeholder in the HTML shell that becomes the page element.
pub const PLACEHOLDER: &str = "@inertia";

const DEFAULT_SHELL: &str = "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n</head>\n\
<body>\n@inertia\n</body>\n</html>\n";

/// Stands in for a shell file that does not exist yet.
const NOT_BUILT: &str = "<!DOCTYPE html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
<title>Frontend not built</title>\n</head>\n<body>\n\
<p>The frontend is not built yet. Build it, then reload this page.</p>\n\
@inertia\n</body>\n</html>\n";

/// The app's Inertia settings, registered in
/// [`Hooks::after_context`](crate::app::Hooks::after_context):
///
/// ```rust,ignore (needs an app)
/// ctx.shared_store.insert(InertiaConfig::from_file("frontend/dist/index.html"));
/// ```
#[derive(Debug, Clone)]
pub struct InertiaConfig {
    version: String,
    shell: String,
    file: Option<PathBuf>,
    shared: Map<String, Value>,
}

impl InertiaConfig {
    /// A config whose asset version is `version`, with the default shell.
    /// Use something that changes when the built assets do, such as a hash.
    #[must_use]
    pub fn new(version: impl Into<String>) -> Self {
        Self {
            version: version.into(),
            shell: DEFAULT_SHELL.to_string(),
            file: None,
            shared: Map::new(),
        }
    }

    /// Takes the shell from the HTML file the frontend build writes, and a
    /// hash of that file as the asset version: it names the built assets, so
    /// it changes when they do. The file is read on each request, so a new
    /// build needs no restart. While it does not exist, a browser visit says
    /// that the frontend is not built.
    #[must_use]
    pub fn from_file(path: impl Into<PathBuf>) -> Self {
        Self {
            file: Some(path.into()),
            ..Self::new("")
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

    /// A prop every page of the app carries, such as the app's name.
    /// [`Inertia::share`] is the one for a value that depends on the request.
    #[must_use]
    pub fn share(mut self, key: &str, value: impl Serialize) -> Self {
        self.shared.insert(key.to_string(), to_prop(value));
        self
    }

    /// The config with the shell file, if there is one, read.
    async fn load(mut self) -> Self {
        let Some(path) = &self.file else {
            return self;
        };
        match tokio::fs::read_to_string(path).await {
            Ok(shell) => {
                let mut hasher = DefaultHasher::new();
                shell.hash(&mut hasher);
                self.version = format!("{:016x}", hasher.finish());
                self.shell = shell;
            }
            Err(err) => {
                tracing::warn!(
                    path = %path.display(),
                    error = %err,
                    "inertia: the shell cannot be read; is the frontend built?"
                );
                self.shell = NOT_BUILT.to_string();
            }
        }
        self
    }
}

impl Default for InertiaConfig {
    fn default() -> Self {
        Self::new("")
    }
}

/// What the previous request flashed for this one.
#[derive(Debug, Clone, Default)]
struct Flashed {
    errors: Map<String, Value>,
    messages: Map<String, Value>,
}

impl Flashed {
    #[cfg(feature = "auth")]
    fn from_parts(parts: &Parts) -> Self {
        parts
            .extensions
            .get::<std::sync::Arc<crate::auth::session::FlashData>>()
            .map(|flash| Self {
                errors: flash
                    .e
                    .iter()
                    .filter_map(|(field, messages)| {
                        Some((field.clone(), Value::from(messages.first()?.clone())))
                    })
                    .collect(),
                messages: flash
                    .m
                    .iter()
                    .map(|(key, message)| (key.clone(), Value::from(message.clone())))
                    .collect(),
            })
            .unwrap_or_default()
    }

    #[cfg(not(feature = "auth"))]
    fn from_parts(_: &Parts) -> Self {
        Self::default()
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
    is_prefetch: bool,
    error_bag: Option<String>,
    flashed: Flashed,
    shared: Map<String, Value>,
    #[cfg(feature = "auth")]
    head: Option<(axum::http::HeaderMap, axum::http::Extensions)>,
}

impl Inertia {
    /// Send `session` with the response: what the handler changed in it, and
    /// its flash.
    ///
    /// ```rust,ignore (needs an app)
    /// let session = session.flash("notice", "Post was created.")?;
    /// inertia.session(session)?.redirect(&path(show, &post)?)
    /// ```
    ///
    /// # Errors
    ///
    /// When the cookie key is unavailable, or the session does not fit in a
    /// cookie.
    #[cfg(feature = "auth")]
    pub fn session(mut self, session: crate::auth::session::Session) -> Result<Self> {
        self.head = Some(session.into_head()?);
        Ok(self)
    }

    /// `res`, with the session given to [`session`](Self::session).
    #[cfg_attr(not(feature = "auth"), allow(unused_mut, clippy::unused_self))]
    fn finish(&self, mut res: Response) -> Response {
        #[cfg(feature = "auth")]
        if let Some((headers, extensions)) = &self.head {
            for (name, value) in headers {
                res.headers_mut().append(name, value.clone());
            }
            res.extensions_mut().extend(extensions.clone());
        }
        res
    }

    /// Props every page of this request carries, besides its own (Rails'
    /// `inertia_share`). The page's own props win a clash.
    #[must_use]
    pub fn share(mut self, key: &str, value: impl Serialize) -> Self {
        self.shared.insert(key.to_string(), to_prop(value));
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
        let mut res = if self.is_visit {
            let mut res = axum::Json(page).into_response();
            res.headers_mut()
                .insert(X_INERTIA, HeaderValue::from_static("true"));
            res
        } else {
            axum::response::Html(self.html(&page)?).into_response()
        };
        #[cfg(feature = "auth")]
        if let Some(cookie) = super::middleware::forgery_protection::current_token()
            .and_then(|token| token.xsrf_cookie())
        {
            res.headers_mut().append(header::SET_COOKIE, cookie);
        }
        vary(&mut res);
        Ok(self.finish(res))
    }

    /// The page object of the protocol: `component`, `props`, `url`,
    /// `version` and, when there are messages, `flash`, with a partial reload
    /// applied to the props.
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
        let mut merged = self.config.shared.clone();
        merged.extend(self.shared.clone());
        merged.insert("errors".to_string(), self.errors());
        merged.extend(own);
        if self.partial_component.as_deref() == Some(component) {
            let errors = merged.remove("errors");
            if !self.only.is_empty() {
                merged = pick(&merged, &self.only);
            }
            for path in &self.except {
                omit(&mut merged, path);
            }
            merged.extend(errors.map(|errors| ("errors".to_string(), errors)));
        }
        let mut page = json!({
            "component": component,
            "props": merged,
            "url": self.url,
            "version": self.config.version,
        });
        if !self.flashed.messages.is_empty() {
            page["flash"] = Value::Object(self.flashed.messages.clone());
        }
        Ok(page)
    }

    /// The flashed validation errors, under the bag the request names.
    fn errors(&self) -> Value {
        let errors = Value::Object(self.flashed.errors.clone());
        match &self.error_bag {
            Some(bag) if !self.flashed.errors.is_empty() => json!({ bag: errors }),
            _ => errors,
        }
    }

    /// Send the client to `to`, inside the app: `303` after a `PUT`, `PATCH`
    /// or `DELETE` (the client then follows with a `GET`), `302` otherwise.
    /// A browser drops the `#fragment` of a redirect it follows for the
    /// client, so such an address goes in a `409` with `X-Inertia-Redirect`.
    ///
    /// # Errors
    ///
    /// When `to` is not a valid header value.
    pub fn redirect(&self, to: &str) -> Result<Response> {
        if self.is_visit && !self.is_prefetch && to.contains('#') {
            return Ok(self.finish(conflict(X_INERTIA_REDIRECT, to)?));
        }
        let status = if matches!(self.method, Method::PUT | Method::PATCH | Method::DELETE)
            || self.method.as_str() == "QUERY"
        {
            StatusCode::SEE_OTHER
        } else {
            StatusCode::FOUND
        };
        let mut res = status.into_response();
        res.headers_mut().insert(header::LOCATION, address(to)?);
        vary(&mut res);
        Ok(self.finish(res))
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
        Ok(self.finish(conflict(X_INERTIA_LOCATION, to)?))
    }

    fn html(&self, page: &Value) -> Result<String> {
        let data = escape(&serde_json::to_string(page)?);
        let element = format!(
            r#"<script data-page="app" type="application/json">{data}</script><div id="app"></div>"#
        );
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

/// Escape JSON for a `<script>` element: nothing in it can close the element
/// or open a comment.
fn escape(json: &str) -> String {
    json.replace('<', "\\u003C").replace('/', "\\/")
}

fn to_prop(value: impl Serialize) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn address(to: &str) -> Result<HeaderValue> {
    super::format::location(to).map_err(|err| Error::Message(err.to_string()))
}

/// `Vary: X-Inertia`: the same address answers HTML or JSON.
fn vary(res: &mut Response) {
    res.headers_mut()
        .append(header::VARY, HeaderValue::from_static(X_INERTIA));
}

/// The `409` that sends the client to `to`, named in the header `name`.
fn conflict(name: &'static str, to: &str) -> Result<Response> {
    let mut res = StatusCode::CONFLICT.into_response();
    res.headers_mut().insert(name, address(to)?);
    vary(&mut res);
    Ok(res)
}

/// The props named by `paths`, where `a.b` is `b` inside `a`.
fn pick(props: &Map<String, Value>, paths: &[String]) -> Map<String, Value> {
    let mut picked = Map::new();
    for path in paths {
        pick_into(&mut picked, props, path);
    }
    picked
}

fn pick_into(picked: &mut Map<String, Value>, props: &Map<String, Value>, path: &str) {
    if let Some(value) = props.get(path) {
        picked.insert(path.to_string(), value.clone());
        return;
    }
    let Some((head, rest)) = path.split_once('.') else {
        return;
    };
    let Some(Value::Object(inner)) = props.get(head) else {
        return;
    };
    let into = picked
        .entry(head)
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(into) = into {
        pick_into(into, inner, rest);
    }
}

/// Removes the prop named by `path`, where `a.b` is `b` inside `a`.
fn omit(props: &mut Map<String, Value>, path: &str) {
    if props.remove(path).is_some() {
        return;
    }
    if let Some((head, rest)) = path.split_once('.')
        && let Some(Value::Object(inner)) = props.get_mut(head)
    {
        omit(inner, rest);
    }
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
        let config = store.get::<InertiaConfig>().unwrap_or_default();
        let config = Arc::new(config.load().await);
        let headers = &parts.headers;
        let inertia =
            header_str(headers, X_INERTIA).is_some_and(|v| v.eq_ignore_ascii_case("true"));
        // The address the browser has, also under a nested router.
        let uri = parts
            .extensions
            .get::<OriginalUri>()
            .map_or(&parts.uri, |uri| &uri.0);
        let url = uri
            .path_and_query()
            .map_or_else(|| uri.path().to_string(), ToString::to_string);

        if inertia && parts.method == Method::GET {
            let sent = header_str(headers, X_INERTIA_VERSION).unwrap_or_default();
            if sent != config.version {
                let mut res =
                    conflict(X_INERTIA_LOCATION, &url).unwrap_or_else(IntoResponse::into_response);
                if let Ok(version) = HeaderValue::try_from(config.version.as_str()) {
                    res.headers_mut().insert(X_INERTIA_VERSION, version);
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
            is_prefetch: header_str(headers, "purpose") == Some("prefetch"),
            error_bag: header_str(headers, X_INERTIA_ERROR_BAG)
                .filter(|bag| !bag.is_empty())
                .map(str::to_string),
            flashed: Flashed::from_parts(parts),
            shared: Map::new(),
            #[cfg(feature = "auth")]
            head: None,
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

    #[test]
    fn an_address_outside_ascii_is_percent_encoded() {
        assert_eq!(address("/caf\u{e9}?q=a%20b").unwrap(), "/caf%C3%A9?q=a%20b");
        assert!(address("/a\r\nx: y").is_err());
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
        let (_, rest) = body
            .split_once(r#"<script data-page="app" type="application/json">"#)
            .unwrap();
        let (data, rest) = rest.split_once("</script>").unwrap();
        assert!(rest.starts_with(r#"<div id="app"></div>"#));
        // Nothing in the data can end the script element.
        assert!(!data.contains('<'));
        assert!(!data.contains("</"));
        assert!(data.contains(r"\u003Cb>"));
        let page: Value = serde_json::from_str(data).unwrap();
        assert_eq!(page["component"], "Posts/Show");
        assert_eq!(page["url"], "/posts/7?tab=a");
        assert_eq!(page["version"], "v1");
        assert_eq!(page["props"]["title"], "<b>\"Hi\" & 'bye'</b>");
        assert_eq!(page["props"]["errors"], json!({}));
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
        assert_eq!(headers[X_INERTIA_VERSION], "v2");
        assert_eq!(headers[header::VARY], "x-inertia");
        // With this header the client would take the 409 for a page.
        assert!(!headers.contains_key(X_INERTIA));

        // Only a GET can be repeated by reloading.
        let (status, _, _) =
            send(&app, visit("PUT", "/posts/7").body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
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
        let props = page["props"].as_object().unwrap();
        assert_eq!(names(props), ["errors", "title"]);
        assert!(props["title"].is_string());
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
        let props = page["props"].as_object().unwrap();
        assert_eq!(names(props), ["errors", "flash", "id", "title"]);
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
        assert!(body.starts_with(r#"<main><script data-page="app""#));
        assert!(body.ends_with(r#"<div id="app"></div></main>"#));

        let without = app(Some(InertiaConfig::new("v1").shell("<body>x</body>")));
        let (_, _, body) = send(
            &without,
            Request::get("/posts/7").body(Body::empty()).unwrap(),
        )
        .await;
        assert!(body.starts_with("<body>x<script data-page=\"app\""));
        assert!(body.ends_with("<div id=\"app\"></div>\n</body>"));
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
            is_prefetch: false,
            error_bag: None,
            flashed: Flashed::default(),
            shared: Map::new(),
            #[cfg(feature = "auth")]
            head: None,
        };
        assert!(inertia.page("Home", vec![1, 2]).is_err());
    }

    fn names(props: &Map<String, Value>) -> Vec<&str> {
        let mut names: Vec<_> = props.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    async fn nested(inertia: Inertia) -> Result<Response> {
        inertia.render(
            "Home",
            json!({ "auth": { "user": { "name": "Ann", "email": "ann@example.com" }, "can": [1] },
                    "posts": [1, 2] }),
        )
    }

    async fn partial(only: &str, except: &str) -> Value {
        let app = Router::new()
            .route("/", get(nested))
            .with_state(Arc::new(SharedStore::default()));
        let req = Request::get("/")
            .header(X_INERTIA, "true")
            .header(X_INERTIA_PARTIAL_COMPONENT, "Home")
            .header(X_INERTIA_PARTIAL_DATA, only)
            .header(X_INERTIA_PARTIAL_EXCEPT, except)
            .body(Body::empty())
            .unwrap();
        let (_, _, body) = send(&app, req).await;
        serde_json::from_str::<Value>(&body).unwrap()["props"].take()
    }

    #[tokio::test]
    async fn a_partial_reload_reaches_into_a_prop_with_a_dot() {
        assert_eq!(
            partial("auth.user.name,auth.can", "").await,
            json!({ "errors": {}, "auth": { "user": { "name": "Ann" }, "can": [1] } })
        );
        assert_eq!(
            partial("", "auth.user.email,posts").await,
            json!({ "errors": {}, "auth": { "user": { "name": "Ann" }, "can": [1] } })
        );
        assert_eq!(
            partial("auth.nope.x,errors", "errors").await["errors"],
            json!({})
        );
    }

    #[tokio::test]
    async fn a_redirect_to_a_fragment_is_left_to_the_client() {
        let router = Router::new()
            .route(
                "/go",
                get(|inertia: Inertia| async move { inertia.redirect("/posts/7#reply") }),
            )
            .with_state(Arc::new(SharedStore::default()));
        let visit = || Request::get("/go").header(X_INERTIA, "true");
        let (status, headers, _) = send(&router, visit().body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(headers[X_INERTIA_REDIRECT], "/posts/7#reply");

        let prefetch = visit().header("purpose", "prefetch");
        let (status, _, _) = send(&router, prefetch.body(Body::empty()).unwrap()).await;
        assert_eq!(status, StatusCode::FOUND);
    }

    #[tokio::test]
    async fn the_url_is_the_one_the_browser_has() {
        let router = Router::new()
            .nest("/admin", Router::new().route("/home", get(nested)))
            .with_state(Arc::new(SharedStore::default()));
        let req = Request::get("/admin/home?page=2")
            .header(X_INERTIA, "true")
            .body(Body::empty())
            .unwrap();
        let (_, _, body) = send(&router, req).await;
        let page: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(page["url"], "/admin/home?page=2");
    }

    #[tokio::test]
    async fn every_page_carries_the_props_of_the_config() {
        let config = InertiaConfig::new("v1")
            .share("app", "Blog")
            .share("flash", "never");
        let req = visit("GET", "/posts/7").body(Body::empty()).unwrap();
        let (_, _, body) = send(&app(Some(config)), req).await;
        let page: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(page["props"]["app"], "Blog");
        // The request's own share wins.
        assert_eq!(page["props"]["flash"], "saved");
    }

    #[tokio::test]
    async fn a_new_build_changes_the_shell_and_the_version() {
        let dir = tree_fs::TreeBuilder::default().create().unwrap();
        let file = dir.root.join("index.html");
        let app = app(Some(InertiaConfig::from_file(&file)));
        let version = |body: &str| {
            let (_, rest) = body.split_once(r#"application/json">"#).unwrap();
            let (data, _) = rest.split_once("</script>").unwrap();
            let page: Value = serde_json::from_str(data).unwrap();
            page["version"].as_str().unwrap().to_string()
        };
        let browser = || Request::get("/posts/7").body(Body::empty()).unwrap();

        let (status, _, body) = send(&app, browser()).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("The frontend is not built yet"));
        assert_eq!(version(&body), "");

        std::fs::write(&file, "<body>@inertia<i>app-1.js</i></body>").unwrap();
        let (_, _, body) = send(&app, browser()).await;
        assert!(body.ends_with("</div><i>app-1.js</i></body>"));
        let first = version(&body);
        assert!(!first.is_empty());

        let visit = |version: &str| {
            Request::get("/posts/7")
                .header(X_INERTIA, "true")
                .header(X_INERTIA_VERSION, version)
                .body(Body::empty())
                .unwrap()
        };
        assert_eq!(send(&app, visit(&first)).await.0, StatusCode::OK);

        std::fs::write(&file, "<body>@inertia<i>app-2.js</i></body>").unwrap();
        let (status, headers, _) = send(&app, visit(&first)).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_ne!(headers[X_INERTIA_VERSION], first.as_str());
    }
}
