//! This module contains utility functions for generating HTTP responses that
//! are commonly used in web applications. These functions simplify the process
//! of creating responses with various data types.
//!
//! # Example:
//!
//! This example illustrates how to construct a JSON-formatted response using a
//! Rust struct.
//!
//! ```rust
//! use loco_rs::prelude::*;
//! use serde::Serialize;
//!
//! #[derive(Serialize)]
//! pub struct Health {
//!     pub ok: bool,
//! }
//!
//! async fn ping() -> Result<Response> {
//!    format::json(Health { ok: true })
//! }
//! ```
use std::convert::TryInto;

use axum::{
    body::Body,
    http::{header, response::Builder, HeaderName, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::Cookie;
use serde::Serialize;
use serde_json::json;

use crate::{
    controller::{
        middleware::format::RespondTo,
        views::{self, ViewRenderer},
        ErrorDetail,
    },
    Error, Result,
};

/// Returns an empty response.
///
/// # Example:
///
/// This example illustrates how to return an empty response.
/// ```rust
/// use loco_rs::prelude::*;
///
/// async fn endpoint() -> Result<Response> {
///    format::empty()
/// }
/// ```
///
/// # Errors
///
/// Currently this function doesn't return any error. this is for feature
/// functionality
pub fn empty() -> Result<Response> {
    render().empty()
}

/// Returns a response containing the provided text.
///
/// # Example:
///
/// This example illustrates how to return an text response.
/// ```rust
/// use loco_rs::prelude::*;
///
/// async fn endpoint() -> Result<Response> {
///    format::text("MESSAGE-RESPONSE")
/// }
/// ```
///
/// # Errors
///
/// Currently this function doesn't return any error. this is for feature
/// functionality
pub fn text(t: &str) -> Result<Response> {
    render().text(t)
}

/// What [`json()`] sends: any type that is [`Serialize`]. The trait is here for the error a type
/// that is not one gets, which is most often a model.
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot be sent as JSON: it does not implement `serde::Serialize`",
    label = "not a response body",
    note = "if this is a model, do not derive `Serialize` on it: every column would go on the wire, private ones too. Write a struct in `src/views/` with the fields to show, derive `Serialize` on that, and send `format::json(PostView::from(post))`",
    note = "if it is already a type of your own for the response, add `#[derive(serde::Serialize)]` to it"
)]
pub trait JsonBody: Serialize {}

#[diagnostic::do_not_recommend]
impl<T: Serialize> JsonBody for T {}

/// The error of a response body that does not serialize: names the type, and says what the
/// handler already did.
pub(crate) fn not_serialized<T>(err: &serde_json::Error) -> crate::Error {
    crate::Error::Message(format!(
        "the response was not sent: `{}` does not serialize to JSON: {err}. What the handler \
         wrote to the database before this is saved",
        std::any::type_name::<T>()
    ))
}

/// Returns a JSON response containing the provided data.
///
/// # Example:
///
/// This example illustrates how to construct a JSON-formatted response using a
/// Rust struct.
///
/// ```rust
/// use loco_rs::prelude::*;
/// use serde::Serialize;
///
/// #[derive(Serialize)]
/// pub struct Health {
///     pub ok: bool,
/// }
///
/// async fn endpoint() -> Result<Response> {
///    format::json(Health { ok: true })
/// }
/// ```
///
/// # Errors
///
/// When `t` does not serialize: a `500` whose log line names the type. The
/// handler has run by then, so its writes are saved, as in Rails.
pub fn json<T: JsonBody>(t: T) -> Result<Response> {
    render().json(t)
}

/// Respond with empty json (`{}`)
///
/// # Errors
///
/// This function will return an error if serde fails
pub fn empty_json() -> Result<Response> {
    json(json!({}))
}

/// Returns an HTML response
///
/// # Example:
///
/// ```rust
/// use loco_rs::prelude::*;
///
/// async fn endpoint() -> Result<Response> {
///    format::html("hello, world")
/// }
/// ```
///
/// # Errors
///
/// Currently this function doesn't return any error. this is for feature
/// functionality
pub fn html(content: &str) -> Result<Response> {
    render().html(content)
}

/// Returns a YAML response
///
/// # Example:
///
/// ```rust
/// use loco_rs::prelude::*;
///
/// pub async fn openapi_spec_yaml() -> Result<Response> {
///     format::yaml("openapi: 3.1.0\ninfo:\n  title: Loco Demo\n  ")
/// }
/// ```
///
/// # Errors
///
/// Currently this function doesn't return any error. this is for feature
/// functionality
pub fn yaml(content: &str) -> Result<Response> {
    Ok(Builder::new()
        .header(header::CONTENT_TYPE, "application/yaml")
        .body(Body::from(content.to_string()))?
        .into_response())
}

/// Returns an redirect response
///
/// # Example:
///
/// ```rust
/// use loco_rs::prelude::*;
///
/// async fn login() -> Result<Response> {
///    format::redirect("/dashboard")
/// }
/// ```
///
/// # Errors
///
/// Currently this function doesn't return any error. this is for feature
/// functionality
pub fn redirect(to: &str) -> Result<Response> {
    render().redirect(to)
}

/// Render template located by `key`
///
/// # Errors
///
/// This function will return an error if rendering fails
pub fn view<V, S>(v: &V, key: &str, data: S) -> Result<Response>
where
    V: ViewRenderer,
    S: Serialize,
{
    render().view(v, key, data)
}

/// Render template from string
///
/// # Errors
///
/// This function will return an error if rendering fails
pub fn template<S>(template: &str, data: S) -> Result<Response>
where
    S: Serialize,
{
    render().template(template, data)
}

/// Answers one action in the format the request asked for, like Rails'
/// `respond_to do |format| ... end`.
///
/// Give a branch per format; only the one that matches runs. A request
/// with no clear preference (no `Accept`, `*/*`, a form post) gets the
/// first branch given. A request for a format with no branch gets
/// `406 Not Acceptable`.
///
/// ```rust
/// use loco_rs::prelude::*;
/// use serde_json::json;
///
/// async fn show(
///     Format(respond_to): Format,
///     ViewEngine(v): ViewEngine<TeraView>,
/// ) -> Result<Response> {
///     let post = json!({ "id": 1, "title": "Hello" });
///     format::respond_to(&respond_to)
///         .html(|| format::view(&v, "posts/show.html", json!({ "post": &post })))
///         .json(|| format::json(&post))
///         .render()
/// }
/// ```
pub fn respond_to(format: &RespondTo) -> Responder<'_> {
    Responder {
        format,
        answer: None,
    }
}

/// Renders `key` with `data` for a browser, or `data` itself as JSON for a
/// JSON request, like the Rails `respond_with` responder.
///
/// Use it when the template and the API show the same data. It is
/// [`respond_to`] with an `html` and a `json` branch.
///
/// # Errors
///
/// When rendering fails, or the request asked for a format that is neither
/// HTML nor JSON (`406`).
pub fn respond_with<V, S>(v: &V, format: &RespondTo, key: &str, data: S) -> Result<Response>
where
    V: ViewRenderer,
    S: JsonBody,
{
    let data = serde_json::to_value(data).map_err(|err| not_serialized::<S>(&err))?;
    respond_to(format)
        .html(|| view(v, key, &data))
        .json(|| json(&data))
        .render()
}

/// Built by [`respond_to`]; see there.
#[must_use = "call `render()` to get the response"]
pub struct Responder<'a> {
    format: &'a RespondTo,
    answer: Option<Result<Response>>,
}

impl Responder<'_> {
    fn branch<F>(mut self, wanted: &RespondTo, f: F) -> Self
    where
        F: FnOnce() -> Result<Response>,
    {
        if self.answer.is_none() && self.accepts(wanted) {
            self.answer = Some(f());
        }
        self
    }

    fn accepts(&self, wanted: &RespondTo) -> bool {
        match self.format {
            // No preference: the first branch given wins.
            RespondTo::None | RespondTo::Other(_) => true,
            explicit => explicit == wanted,
        }
    }

    /// The answer for a browser (`text/html`).
    pub fn html<F>(self, f: F) -> Self
    where
        F: FnOnce() -> Result<Response>,
    {
        self.branch(&RespondTo::Html, f)
    }

    /// The answer for `application/json`, `.json` paths and the JSON
    /// prefix of the [`respond_to`](crate::controller::middleware::respond_to)
    /// middleware.
    pub fn json<F>(self, f: F) -> Self
    where
        F: FnOnce() -> Result<Response>,
    {
        self.branch(&RespondTo::Json, f)
    }

    /// The answer for `application/xml` or `text/xml`.
    pub fn xml<F>(self, f: F) -> Self
    where
        F: FnOnce() -> Result<Response>,
    {
        self.branch(&RespondTo::Xml, f)
    }

    /// The answer for any format no earlier branch took, like Rails'
    /// `format.any`.
    pub fn any<F>(mut self, f: F) -> Self
    where
        F: FnOnce() -> Result<Response>,
    {
        if self.answer.is_none() {
            self.answer = Some(f());
        }
        self
    }

    /// The chosen branch's response.
    ///
    /// # Errors
    ///
    /// The branch's own error, or `406 Not Acceptable` when no branch
    /// matched the requested format.
    pub fn render(self) -> Result<Response> {
        self.answer.unwrap_or_else(|| {
            Err(Error::CustomError(
                StatusCode::NOT_ACCEPTABLE,
                ErrorDetail::new(
                    "not_acceptable",
                    "This action cannot answer in the requested format",
                ),
            ))
        })
    }
}

#[derive(Debug)]
pub struct RenderBuilder {
    response: Builder,
}

impl RenderBuilder {
    #[must_use]
    pub fn new() -> Self {
        Self {
            response: Builder::new().status(StatusCode::OK),
        }
    }

    /// Get an Axum response builder (escape hatch, leaving this builder)
    #[must_use]
    pub fn response(self) -> Builder {
        self.response
    }

    /// Add a status code
    #[must_use]
    pub fn status<T>(self, status: T) -> Self
    where
        StatusCode: TryFrom<T>,
        <StatusCode as TryFrom<T>>::Error: Into<axum::http::Error>,
    {
        Self {
            response: self.response.status(status),
        }
    }

    /// Add a single header
    #[must_use]
    pub fn header<K, V>(self, key: K, value: V) -> Self
    where
        HeaderName: TryFrom<K>,
        <HeaderName as TryFrom<K>>::Error: Into<axum::http::Error>,
        HeaderValue: TryFrom<V>,
        <HeaderValue as TryFrom<V>>::Error: Into<axum::http::Error>,
    {
        Self {
            response: self.response.header(key, value),
        }
    }

    /// Add an etag
    ///
    /// # Errors
    ///
    /// This function will return an error if provided etag value is illegal
    /// (not visible ASCII)
    pub fn etag(self, etag: &str) -> Result<Self> {
        Ok(Self {
            response: self
                .response
                .header(header::ETAG, HeaderValue::from_str(etag)?),
        })
    }

    /// Add a collection of cookies to the response
    ///
    /// # Errors
    /// Returns error if cookie values are illegal
    pub fn cookies(self, cookies: &[Cookie<'_>]) -> Result<Self> {
        let mut res = self.response;
        for cookie in cookies {
            let header_value = cookie.encoded().to_string().parse::<HeaderValue>()?;
            res = res.header(header::SET_COOKIE, header_value);
        }
        Ok(Self { response: res })
    }

    /// Send `session` with the response: what the handler changed in it, and
    /// its flash.
    ///
    /// ```rust,ignore (needs an app)
    /// let session = session.flash("notice", "Signed out.")?;
    /// format::render().session(session)?.redirect("/")
    /// ```
    ///
    /// # Errors
    ///
    /// When the cookie key is unavailable, or the session does not fit in a
    /// cookie.
    #[cfg(feature = "auth")]
    pub fn session(mut self, session: crate::auth::session::Session) -> Result<Self> {
        let (headers, extensions) = session.into_head()?;
        for (name, value) in &headers {
            self.response = self.response.header(name, value);
        }
        if let Some(own) = self.response.extensions_mut() {
            own.extend(extensions);
        }
        Ok(self)
    }

    /// Finalize and return a text response
    ///
    /// # Errors
    ///
    /// This function will return an error if IO fails
    pub fn text(self, content: &str) -> Result<Response> {
        Ok(self
            .response
            .header(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            )
            .body(Body::from(content.to_string()))?)
    }

    /// Finalize and return an empty response
    ///
    /// # Errors
    ///
    /// This function will return an error if IO fails
    pub fn empty(self) -> Result<Response> {
        Ok(self.response.body(Body::empty())?)
    }

    /// Render template located by `key`
    ///
    /// # Errors
    ///
    /// This function will return an error if rendering fails
    pub fn view<V, S>(self, v: &V, key: &str, data: S) -> Result<Response>
    where
        V: ViewRenderer,
        S: Serialize,
    {
        let started = std::time::Instant::now();
        let content = v.render(key, data)?;
        crate::instrumentation::view_rendered(started);
        self.html(&content)
    }

    /// Render template located by `key`
    ///
    /// # Errors
    ///
    /// This function will return an error if rendering fails
    pub fn template<S>(self, template: &str, data: S) -> Result<Response>
    where
        S: Serialize,
    {
        let content = views::template(template, data)?;
        self.html(&content)
    }

    /// Finalize and return a HTML response
    ///
    /// # Errors
    ///
    /// This function will return an error if IO fails
    pub fn html(self, content: &str) -> Result<Response> {
        Ok(self
            .response
            .header(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/html; charset=utf-8"),
            )
            .body(Body::from(content.to_string()))?)
    }

    /// Finalize and return a JSON response
    ///
    /// # Errors
    ///
    /// When `item` does not serialize, or an invalid status or header was set
    /// earlier on this builder. The error names the type and what failed; it
    /// is logged and reported like any other error a handler returns, and the
    /// client gets a plain `500`.
    pub fn json<T>(self, item: T) -> Result<Response>
    where
        T: JsonBody,
    {
        // A `Vec`: a timestamp is written in a dozen pieces, and it takes each with less work than
        // `BytesMut` does.
        match serde_json::to_vec(&item) {
            Ok(body) => Ok(self
                .response
                .header(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/json"),
                )
                .body(Body::from(body))?),
            Err(err) => Err(not_serialized::<T>(&err)),
        }
    }

    /// Finalize and redirect request
    ///
    /// # Errors
    ///
    /// This function will return an error if IO fails
    pub fn redirect(self, to: &str) -> Result<Response> {
        self.redirect_with_header_key(header::LOCATION, to)
    }

    /// Finalizes the HTTP response and redirects to a specified location using
    /// a dynamic header key.
    ///
    /// Characters outside ASCII are percent-encoded, as a browser does with an
    /// address typed in.
    ///
    /// Mirrors `axum::response::Redirect`'s behavior: if `to` is not a legal
    /// header value, this returns a `500 Internal Server Error` text response
    /// (matching `axum::response::Redirect::into_response`) instead of
    /// propagating an `Err`.
    ///
    /// # Errors
    ///
    /// This function will return an error if IO fails
    pub fn redirect_with_header_key<K>(self, key: K, to: &str) -> Result<Response>
    where
        K: TryInto<HeaderName>,
        <K as TryInto<HeaderName>>::Error: Into<axum::http::Error>,
    {
        match location(to) {
            Ok(location) => Ok(self
                .response
                .status(StatusCode::SEE_OTHER)
                .header(key, location)
                .body(Body::empty())?),
            Err(err) => Ok((StatusCode::INTERNAL_SERVER_ERROR, err.to_string()).into_response()),
        }
    }
}

impl Default for RenderBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[must_use]
pub fn render() -> RenderBuilder {
    RenderBuilder::new()
}

/// `to` as the value of a `Location` header, which holds ASCII only: other
/// characters are percent-encoded, and the rest is left as it is.
pub(crate) fn location(to: &str) -> Result<HeaderValue, axum::http::header::InvalidHeaderValue> {
    use std::fmt::Write;

    let mut encoded = String::with_capacity(to.len());
    for ch in to.chars() {
        if ch.is_ascii() {
            encoded.push(ch);
        } else {
            for byte in ch.encode_utf8(&mut [0; 4]).bytes() {
                let _ = write!(encoded, "%{byte:02X}");
            }
        }
    }
    HeaderValue::try_from(encoded)
}

#[cfg(test)]
mod tests {

    use axum::http::Response;
    use insta::assert_debug_snapshot;

    use super::*;
    use crate::prelude::*;

    async fn response_body_to_string(response: Response<Body>) -> String {
        let bytes = axum::body::to_bytes(response.into_body(), 200)
            .await
            .unwrap();
        std::str::from_utf8(&bytes).unwrap().to_string()
    }

    pub fn get_header_from_response(response: &Response<Body>, header: &str) -> Option<String> {
        Some(response.headers().get(header)?.to_str().ok()?.to_string())
    }

    /// Fails to serialize, like a map whose keys are not strings.
    #[derive(Serialize)]
    struct PostView {
        votes: std::collections::BTreeMap<(i32, i32), i32>,
    }

    #[tokio::test]
    async fn a_body_that_does_not_serialize_names_its_type() {
        let post = || PostView {
            votes: [((1, 2), 3)].into(),
        };
        let wanted = "::PostView` does not serialize to JSON: key must be a string. What the \
                      handler wrote to the database before this is saved";
        let err = json(post()).expect_err("not serializable").to_string();
        assert!(err.contains(wanted), "{err}");

        // `Json(..)` returned as the response goes the same way, and the client sees neither the
        // type nor the reason.
        let response = crate::controller::Json(post()).into_response();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let body = response_body_to_string(response).await;
        assert!(
            !body.contains("PostView") && !body.contains("key must"),
            "{body}"
        );
    }

    #[tokio::test]
    async fn empty_response_format() {
        let response: Response<Body> = empty().unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(response_body_to_string(response).await, String::new());
    }

    #[tokio::test]
    async fn text_response_format() {
        let response_content = "loco";
        let response = text(response_content).unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(response_body_to_string(response).await, response_content);
    }

    #[tokio::test]
    async fn json_response_format() {
        let response_content = serde_json::json!({"loco": "app"});
        let response = json(&response_content).unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(
            response_body_to_string(response).await,
            response_content.to_string()
        );
    }

    #[tokio::test]
    async fn empty_json_response_format() {
        let response = empty_json().unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(
            response_body_to_string(response).await,
            serde_json::json!({}).to_string()
        );
    }

    #[tokio::test]
    async fn html_response_format() {
        let response_content: &str = "<h1>loco</h1>";
        let response = html(response_content).unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(response_body_to_string(response).await, response_content);
    }

    #[tokio::test]
    async fn yaml_response_format() {
        let response_content: &str = "openapi: 3.1.0\ninfo:\n  title: Loco Demo\n  ";
        let response = yaml(response_content).unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(response_body_to_string(response).await, response_content);
    }

    #[tokio::test]
    async fn redirect_encodes_what_a_header_cannot_hold() {
        for (to, sent) in [
            (
                "/caf\u{e9}?q=\u{fc}#\u{1f600}",
                "/caf%C3%A9?q=%C3%BC#%F0%9F%98%80",
            ),
            ("/a%20b?x=1&y=%C3%A9", "/a%20b?x=1&y=%C3%A9"),
        ] {
            let response = redirect(to).unwrap();
            assert_eq!(response.status(), StatusCode::SEE_OTHER);
            assert_eq!(response.headers()[header::LOCATION], sent);
        }
        let response = redirect("/a\r\nset-cookie: b").unwrap();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn redirect_response() {
        let response = redirect("https://loco.rs").unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(response_body_to_string(response).await, String::new());
    }

    // Reads views from disk, which an `embedded-assets` build does not; the gate runs it without.
    #[cfg(not(feature = "embedded-assets"))]
    #[tokio::test]
    async fn view_response() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .add_file("template/test.html", "- {{foo}}")
            .create()
            .unwrap();

        let v = TeraView::from_custom_dir(&tree_fs.root, |_| Ok(())).unwrap();

        assert_debug_snapshot!(view(&v, "template/none.html", serde_json::json!({})));
        let response = view(&v, "template/test.html", serde_json::json!({"foo": "loco"})).unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(&response_body_to_string(response).await, "- loco");
    }

    #[tokio::test]
    async fn template_response() {
        let response = template("- {{foo}}", serde_json::json!({"foo": "loco"})).unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(&response_body_to_string(response).await, "- loco");
    }

    #[tokio::test]
    async fn builder_set_status_code_response() {
        assert_eq!(render().empty().unwrap().status(), 200);
        assert_eq!(render().status(202).empty().unwrap().status(), 202);
    }

    #[tokio::test]
    async fn builder_set_headers_response() {
        assert_eq!(render().empty().unwrap().headers().len(), 0);
        let response = render()
            .header("header-1", "loco")
            .header("header-2", "rs")
            .empty()
            .unwrap();

        assert_eq!(response.headers().len(), 2);
        assert_eq!(
            get_header_from_response(&response, "header-1"),
            Some("loco".to_string())
        );
        assert_eq!(
            get_header_from_response(&response, "header-2"),
            Some("rs".to_string())
        );
    }

    #[tokio::test]
    async fn builder_etag_response() {
        assert_eq!(render().empty().unwrap().headers().len(), 0);
        let response = render().etag("foobar").unwrap().empty().unwrap();

        assert_eq!(response.headers().len(), 1);
        assert_eq!(
            get_header_from_response(&response, "etag"),
            Some("foobar".to_string())
        );
    }

    #[tokio::test]
    async fn builder_cookies_response() {
        let response = render()
            .cookies(&[
                cookie::Cookie::new("foo", "bar"),
                cookie::Cookie::new("baz", "qux"),
            ])
            .unwrap()
            .empty()
            .unwrap();

        assert_debug_snapshot!(response.headers());
    }

    #[tokio::test]
    async fn builder_text_response() {
        let response = render().text("loco").unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(&response_body_to_string(response).await, "loco");
    }

    #[tokio::test]
    async fn builder_empty_response() {
        let response = render().empty().unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(response_body_to_string(response).await, String::new());
    }

    // Reads views from disk, which an `embedded-assets` build does not; the gate runs it without.
    #[cfg(not(feature = "embedded-assets"))]
    #[tokio::test]
    async fn builder_view_response() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .add_file("template/test.html", "- {{foo}}")
            .create()
            .unwrap();

        let v = TeraView::from_custom_dir(&tree_fs.root, |_| Ok(())).unwrap();

        assert_debug_snapshot!(view(&v, "template/none.html", serde_json::json!({})));
        let response = render()
            .view(&v, "template/test.html", serde_json::json!({"foo": "loco"}))
            .unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(&response_body_to_string(response).await, "- loco");
    }

    #[tokio::test]
    async fn builder_template_response() {
        let response = render()
            .template("- {{foo}}", serde_json::json!({"foo": "loco"}))
            .unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(&response_body_to_string(response).await, "- loco");
    }

    #[tokio::test]
    async fn builder_html_response() {
        let response_content = "<h1>loco</h1>";
        let response = render().html(response_content).unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(&response_body_to_string(response).await, response_content);
    }

    #[tokio::test]
    async fn builder_json_response() {
        let response_content = serde_json::json!({"loco": "app"});
        let response = render().json(&response_content).unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(
            response_body_to_string(response).await,
            response_content.to_string()
        );
    }

    #[tokio::test]
    async fn builder_redirect_response() {
        let response = render().redirect("https://loco.rs").unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(response_body_to_string(response).await, String::new());
    }

    #[tokio::test]
    async fn builder_redirect_with_custom_header_response() {
        let response = render()
            .redirect_with_header_key("HX-Redirect", "https://loco.rs")
            .unwrap();

        assert_debug_snapshot!(response);
        assert_eq!(response_body_to_string(response).await, String::new());
    }

    // -- Pinning tests: both entry points (free fn vs. `render().x()`) must
    // produce byte-identical responses (status, headers, body). These guard
    // the collapse of the doubled response-construction API.

    /// A type whose `Serialize` impl always fails, used to exercise the JSON
    /// serialization-error path (which `axum::Json` handles infallibly).
    struct FailSerialize;

    impl serde::Serialize for FailSerialize {
        fn serialize<S>(&self, _serializer: S) -> std::result::Result<S::Ok, S::Error>
        where
            S: serde::Serializer,
        {
            Err(serde::ser::Error::custom("boom"))
        }
    }

    async fn response_signature(
        response: Response<Body>,
    ) -> (axum::http::StatusCode, Vec<(String, String)>, String) {
        let status = response.status();
        let mut headers: Vec<(String, String)> = response
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap().to_string()))
            .collect();
        headers.sort();
        let body = response_body_to_string(response).await;
        (status, headers, body)
    }

    #[tokio::test]
    async fn free_and_builder_agree_on_empty() {
        assert_eq!(
            response_signature(empty().unwrap()).await,
            response_signature(render().empty().unwrap()).await
        );
    }

    #[tokio::test]
    async fn free_and_builder_agree_on_text() {
        assert_eq!(
            response_signature(text("loco").unwrap()).await,
            response_signature(render().text("loco").unwrap()).await
        );
    }

    #[tokio::test]
    async fn free_and_builder_agree_on_html() {
        assert_eq!(
            response_signature(html("<h1>loco</h1>").unwrap()).await,
            response_signature(render().html("<h1>loco</h1>").unwrap()).await
        );
    }

    #[tokio::test]
    async fn free_and_builder_agree_on_json_success() {
        let payload = serde_json::json!({"loco": "app"});
        assert_eq!(
            response_signature(json(&payload).unwrap()).await,
            response_signature(render().json(&payload).unwrap()).await
        );
    }

    #[tokio::test]
    async fn free_and_builder_agree_on_empty_json() {
        assert_eq!(
            response_signature(empty_json().unwrap()).await,
            response_signature(render().json(serde_json::json!({})).unwrap()).await
        );
    }

    #[tokio::test]
    async fn free_and_builder_agree_on_redirect() {
        assert_eq!(
            response_signature(redirect("https://loco.rs").unwrap()).await,
            response_signature(render().redirect("https://loco.rs").unwrap()).await
        );
    }

    #[tokio::test]
    async fn free_and_builder_agree_on_template() {
        let data = serde_json::json!({"foo": "loco"});
        assert_eq!(
            response_signature(template("- {{foo}}", data.clone()).unwrap()).await,
            response_signature(render().template("- {{foo}}", data).unwrap()).await
        );
    }

    // Reads views from disk, which an `embedded-assets` build does not; the gate runs it without.
    #[cfg(not(feature = "embedded-assets"))]
    #[tokio::test]
    async fn free_and_builder_agree_on_view() {
        let tree_fs = tree_fs::TreeBuilder::default()
            .add_file("template/test.html", "- {{foo}}")
            .create()
            .unwrap();
        let v = TeraView::from_custom_dir(&tree_fs.root, |_| Ok(())).unwrap();
        let data = serde_json::json!({"foo": "loco"});

        assert_eq!(
            response_signature(view(&v, "template/test.html", data.clone()).unwrap()).await,
            response_signature(render().view(&v, "template/test.html", data).unwrap()).await
        );
    }

    /// A body that does not serialize is the same error, and the same 500, from
    /// `json()`, `render().json()` and the `Json` type.
    #[tokio::test]
    async fn json_serialization_failure_is_the_same_error_everywhere() {
        let from_free = json(FailSerialize).unwrap_err();
        let from_builder = render().json(FailSerialize).unwrap_err();
        assert_eq!(from_free.to_string(), from_builder.to_string());

        let from_type = crate::controller::Json(FailSerialize).into_response();
        assert_eq!(from_type.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let from_type = response_signature(from_type).await;
        assert_eq!(
            response_signature(from_free.into_response()).await,
            from_type
        );
        assert_eq!(
            response_signature(from_builder.into_response()).await,
            from_type
        );
    }

    /// Previously-divergent path: an invalid redirect target (illegal header
    /// value bytes) made the free `redirect()` (backed by
    /// `axum::response::Redirect`) fall back to an `Ok` 500 response, while
    /// `RenderBuilder::redirect` propagated a Rust `Err` from the deferred
    /// `http::response::Builder` header error. Both are now converged onto
    /// `axum::response::Redirect`'s infallible fallback behavior.
    #[tokio::test]
    async fn redirect_invalid_target_converges_on_axum_redirect_shape() {
        let bad_target = "https://loco.rs/\n";

        let via_free = redirect(bad_target).unwrap();
        let via_builder = render().redirect(bad_target).unwrap();

        assert_eq!(via_free.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            response_signature(via_free).await,
            response_signature(via_builder).await
        );
    }

    async fn answer(format: &RespondTo) -> Result<String> {
        let res = respond_to(format)
            .html(|| html("html"))
            .json(|| json("json"))
            .render()?;
        Ok(response_body_to_string(res).await)
    }

    #[tokio::test]
    async fn respond_to_picks_the_requested_branch() {
        assert_eq!(answer(&RespondTo::Html).await.unwrap(), "html");
        assert_eq!(answer(&RespondTo::Json).await.unwrap(), r#""json""#);
        // No preference: the first branch wins.
        assert_eq!(answer(&RespondTo::None).await.unwrap(), "html");
        assert_eq!(
            answer(&RespondTo::Other("*/*".to_string())).await.unwrap(),
            "html"
        );
    }

    #[tokio::test]
    async fn respond_to_runs_only_the_chosen_branch() {
        let res = respond_to(&RespondTo::Json)
            .html(|| panic!("html branch must not run"))
            .json(|| json("json"))
            .render();
        assert!(res.is_ok());
    }

    #[tokio::test]
    async fn respond_to_without_a_matching_branch_is_not_acceptable() {
        let err = answer(&RespondTo::Xml).await.unwrap_err();
        assert_eq!(err.into_response().status(), StatusCode::NOT_ACCEPTABLE);

        let res = respond_to(&RespondTo::Xml)
            .html(|| html("html"))
            .any(|| text("any"))
            .render()
            .unwrap();
        assert_eq!(response_body_to_string(res).await, "any");
    }
}
