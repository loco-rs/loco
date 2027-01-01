//! Forgery protection: refuses state-changing requests a browser sent on
//! behalf of another site (cross-site request forgery). Rails'
//! `protect_from_forgery`.
//!
//! Two modes, set with `mode:`:
//!
//! * `header` (the default) checks where the request came from. Browsers say
//!   so in `Sec-Fetch-Site`, and older ones in `Origin`. A cross-site
//!   `POST`/`PUT`/`PATCH`/`DELETE` is refused with `403`. A request with
//!   neither header did not come from a browser page (curl, a script, a
//!   server-to-server call) and passes. Nothing to add to forms.
//! * `token` is the classic Rails scheme: every unsafe request must carry the
//!   authenticity token, either in the `X-CSRF-Token` header or in the
//!   `authenticity_token` form field. Templates get it from the
//!   `csrf_field()`, `csrf_meta_tags()` and `csrf_token()` Tera functions,
//!   handlers from the [`CsrfToken`] extractor. Needs the `auth`
//!   feature: the token lives in a signed cookie keyed off
//!   `auth.session.secret`, named `__Host-loco_csrf` when cookies are
//!   `Secure` so a sibling subdomain cannot set it. Token mode runs the
//!   `header` check first, like Rails, so a cross-site request is refused
//!   even when it carries a token. An [Inertia](crate::controller::inertia)
//!   page sets the readable `XSRF-TOKEN` cookie, and the `X-XSRF-TOKEN` header
//!   its client copies it to is accepted too.
//!
//! The `Origin`/`Host` comparison needs the `Host` header the browser sent:
//! a reverse proxy must pass it through (or list the public origin in
//! `trusted_origins`).
//!
//! Paths under an `exempt` prefix (webhooks, a bearer-token API) are never
//! checked.
//!
//! ```yaml
//! server:
//!   middlewares:
//!     forgery_protection:
//!       enable: true
//!       mode: header
//!       exempt:
//!         - /api/webhooks/
//! ```

use axum::{
    extract::Request,
    http::{header, HeaderMap, Method, StatusCode},
    response::{IntoResponse, Response},
    Router as AXRouter,
};
use serde::{Deserialize, Serialize};

use crate::{
    app::AppContext,
    controller::{
        middleware::{
            steps::{self, Enter, Step},
            MiddlewareLayer,
        },
        ErrorDetail,
    },
    Error, Result,
};

/// Default name of the form field that carries the token.
pub const DEFAULT_FIELD: &str = "authenticity_token";
/// Default name of the request header that carries the token.
pub const DEFAULT_HEADER: &str = "x-csrf-token";
/// The header the Inertia client (and axios) copies [`XSRF_COOKIE`] to.
#[cfg(feature = "auth")]
const XSRF_HEADER: &str = "x-xsrf-token";
/// The cookie, readable by scripts, that an Inertia page leaves a masked token
/// in.
#[cfg(feature = "auth")]
const XSRF_COOKIE: &str = "XSRF-TOKEN";
/// Default name of the cookie that holds the token.
pub const DEFAULT_COOKIE: &str = "loco_csrf";

/// How requests are checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Refuse requests whose `Sec-Fetch-Site` / `Origin` say they came from
    /// another site.
    Header,
    /// Require the authenticity token on every unsafe request.
    Token,
}

/// `server.middlewares.forgery_protection` configuration.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ForgeryProtection {
    /// On unless set to `false`. Without a `forgery_protection` block the
    /// check is on when `auth.session` is configured.
    #[serde(default = "default_enable")]
    pub enable: bool,
    /// `header` (default) or `token`.
    #[serde(default = "default_mode")]
    pub mode: Mode,
    /// Path prefixes that are never checked, e.g. `/api/webhooks/`. Each starts with a `/` and
    /// names more than that: `enable: false` turns the check off for every path.
    #[serde(default, deserialize_with = "path_prefixes")]
    pub exempt: Vec<String>,
    /// Other origins allowed to send unsafe requests, as
    /// `scheme://host[:port]`, e.g. `https://admin.example.com`. Applies in
    /// both modes.
    #[serde(default)]
    pub trusted_origins: Vec<String>,
    /// Form field that carries the token (`token` mode).
    #[serde(default = "default_field")]
    pub field: String,
    /// Request header that carries the token (`token` mode).
    #[serde(default = "default_header")]
    pub header: String,
    /// Cookie that holds the token (`token` mode). Gets a `__Host-` prefix
    /// when cookies are `Secure`.
    #[serde(default = "default_cookie")]
    pub cookie: String,
}

impl Default for ForgeryProtection {
    fn default() -> Self {
        super::defaults()
    }
}

const fn default_enable() -> bool {
    true
}

/// A block that is written but empty is on, not absent.
pub(super) fn written<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<ForgeryProtection>, D::Error> {
    Option::deserialize(deserializer).map(|block| Some(block.unwrap_or_default()))
}

/// An empty prefix, from a variable that is set but empty for one, would exempt every path.
fn path_prefixes<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<String>, D::Error> {
    let prefixes = Vec::<String>::deserialize(deserializer)?;
    let names_a_path = |prefix: &String| prefix.starts_with('/') && prefix.len() > 1;
    if prefixes.iter().all(names_a_path) {
        return Ok(prefixes);
    }
    Err(serde::de::Error::custom(
        "a path prefix must start with `/` and be longer than that; to turn the check off for \
         every path, write `enable: false`",
    ))
}

const fn default_mode() -> Mode {
    Mode::Header
}

fn default_field() -> String {
    DEFAULT_FIELD.to_string()
}

fn default_header() -> String {
    DEFAULT_HEADER.to_string()
}

fn default_cookie() -> String {
    DEFAULT_COOKIE.to_string()
}

impl ForgeryProtection {
    fn is_exempt(&self, path: &str) -> bool {
        self.exempt.iter().any(|p| path.starts_with(p.as_str()))
    }
}

/// Whether `method` can change state. `GET`, `HEAD`, `OPTIONS` and `TRACE`
/// must not, so they are never checked.
#[must_use]
pub fn is_unsafe(method: &Method) -> bool {
    !matches!(
        *method,
        Method::GET | Method::HEAD | Method::OPTIONS | Method::TRACE
    )
}

/// `scheme://host[:port]` as a comparable origin: host lowercased, a default
/// port (`:443`, `:80`) the same as none. `None` for `null` or junk.
fn origin_of(text: &str) -> Option<url::Origin> {
    let origin = url::Url::parse(text.trim()).ok()?.origin();
    origin.is_tuple().then_some(origin)
}

/// Whether `headers` say a browser sent the request from another site.
///
/// `Sec-Fetch-Site: same-origin` and `none` (typed in the address bar, a
/// bookmark) pass; `same-site` (a sibling subdomain) does not. Without
/// `Sec-Fetch-Site`, `Origin` must match `Host` (host case and a default
/// port are ignored; the scheme is taken from `Origin`, since the server
/// cannot tell it behind a proxy). Without either header the request is not
/// from a browser page and passes. An `Origin` listed in `trusted` always
/// passes.
#[must_use]
pub fn is_cross_site(headers: &HeaderMap, trusted: &[String]) -> bool {
    let text = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    let sent = text(header::ORIGIN.as_str());
    let origin = sent.and_then(origin_of);
    if origin
        .as_ref()
        .is_some_and(|o| trusted.iter().any(|t| origin_of(t).as_ref() == Some(o)))
    {
        return false;
    }
    if let Some(site) = text("sec-fetch-site") {
        return !matches!(site, "same-origin" | "none");
    }
    if sent.is_none() {
        return false;
    }
    let Some(url::Origin::Tuple(scheme, ..)) = &origin else {
        return true;
    };
    let host = text(header::HOST.as_str()).and_then(|h| origin_of(&format!("{scheme}://{h}")));
    host != origin
}

fn refuse(error: &str, description: &str) -> Response {
    Error::CustomError(StatusCode::FORBIDDEN, ErrorDetail::new(error, description)).into_response()
}

/// The configured middleware, ready to apply. Built by
/// [`default_stack`](super::default_stack) from the
/// config and the app context (which holds the cookie key).
#[derive(Debug, Clone)]
pub struct Middleware {
    config: ForgeryProtection,
    #[cfg(feature = "auth")]
    token: std::result::Result<token::Settings, String>,
}

impl Middleware {
    /// The middleware for `config` in `ctx`.
    #[must_use]
    pub fn new(config: ForgeryProtection, ctx: &AppContext) -> Self {
        #[cfg(feature = "auth")]
        let token = if config.enable && config.mode == Mode::Token {
            token::Settings::new(&config, ctx).map_err(|e| e.to_string())
        } else {
            Err("not in token mode".to_string())
        };
        #[cfg(not(feature = "auth"))]
        let _ = ctx;
        Self {
            config,
            #[cfg(feature = "auth")]
            token,
        }
    }
}

impl MiddlewareLayer for Middleware {
    fn name(&self) -> &'static str {
        "forgery_protection"
    }

    fn is_enabled(&self) -> bool {
        self.config.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(&self.config)
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        match self.config.mode {
            Mode::Header => Ok(Some(Box::new(CheckHeader(self.config.clone())))),
            #[cfg(feature = "auth")]
            Mode::Token => {
                let settings = self
                    .token
                    .clone()
                    .map_err(|e| Error::Message(format!("forgery_protection: {e}")))?;
                Ok(Some(Box::new(token::CheckToken(settings))))
            }
            #[cfg(not(feature = "auth"))]
            Mode::Token => Err(Error::Message(
                "forgery_protection: `mode: token` needs the `auth` feature".to_string(),
            )),
        }
    }

    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

/// The `header` mode check: a refusal for an unsafe, non-exempt request
/// sent from another site.
fn refuse_cross_site(config: &ForgeryProtection, req: &Request) -> Option<Response> {
    if is_unsafe(req.method())
        && !config.is_exempt(req.uri().path())
        && is_cross_site(req.headers(), &config.trusted_origins)
    {
        tracing::warn!(
            method = %req.method(),
            path = req.uri().path(),
            "forgery_protection: refused a cross-site request"
        );
        return Some(refuse(
            "cross_site_request",
            "this request was sent from another site",
        ));
    }
    None
}

struct CheckHeader(ForgeryProtection);

impl Step for CheckHeader {
    fn enter(&self, req: &mut Request) -> Enter {
        refuse_cross_site(&self.0, req)
            .map_or(Enter::Pass, |refused| Enter::Answer(Box::new(refused)))
    }
}

#[cfg(feature = "auth")]
pub use token::{current_token, CsrfToken};

#[cfg(feature = "auth")]
mod token {
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    use std::convert::Infallible;

    use axum::{
        body::{Body, Bytes},
        extract::{DefaultBodyLimit, FromRequest, FromRequestParts, Multipart, Request},
        http::{header, request::Parts, HeaderValue, StatusCode},
        response::{IntoResponse, Response},
    };
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
    use futures_util::future::BoxFuture;
    use rand::RngCore;
    use tower::{Layer, ServiceExt};

    use super::{
        is_unsafe, refuse, refuse_cross_site, ForgeryProtection, XSRF_COOKIE, XSRF_HEADER,
    };
    use crate::{
        app::AppContext,
        auth::cookies::{self, CookieOptions, Key, SignedCookies},
        controller::{
            middleware::{
                limit_payload::DefaultBodyLimitKind,
                steps::{Next, Step},
            },
            ErrorDetail,
        },
        Error, Result,
    };

    const TOKEN_LEN: usize = 32;

    #[derive(Debug, Clone)]
    pub struct Settings {
        config: ForgeryProtection,
        key: Key,
        options: CookieOptions,
        /// `config.cookie`, with `__Host-` in front when cookies are `Secure`.
        cookie: String,
        body_limit: usize,
    }

    impl Settings {
        pub fn new(config: &ForgeryProtection, ctx: &AppContext) -> Result<Self> {
            let body_limit = match ctx
                .config
                .server
                .middlewares
                .limit_payload
                .clone()
                .unwrap_or_default()
                .body_limit
            {
                DefaultBodyLimitKind::Disable => usize::MAX,
                DefaultBodyLimitKind::Limit(limit) => limit,
            };
            let options = CookieOptions::from_config(&ctx.config, &ctx.environment);
            // `__Host-` cookies must be `Secure`, `Path=/` and have no
            // `Domain`, so a sibling subdomain cannot plant one.
            let cookie = if options.secure && !config.cookie.starts_with("__Host-") {
                format!("__Host-{}", config.cookie)
            } else {
                config.cookie.clone()
            };
            Ok(Self {
                config: config.clone(),
                key: cookies::key(ctx)?,
                options,
                cookie,
                body_limit,
            })
        }
    }

    #[derive(Debug)]
    struct Inner {
        raw: [u8; TOKEN_LEN],
        field: String,
        header: String,
        /// Whether cookies are `Secure`.
        secure: bool,
        /// Set once a page used the token, so the cookie is only sent then.
        used: AtomicBool,
    }

    /// The request's authenticity token (`mode: token`).
    ///
    /// Put [`masked`](Self::masked) in a form's hidden field (named
    /// [`field`](Self::field)) or send it in the [`header`](Self::header).
    /// Each call to `masked` returns a different string for the same token,
    /// so the token does not leak through compressed responses (BREACH).
    ///
    /// Templates rendered during the request reach the same token through the
    /// `csrf_token()`, `csrf_field()` and `csrf_meta_tags()` Tera functions.
    #[derive(Debug, Clone)]
    pub struct CsrfToken(Arc<Inner>);

    tokio::task_local! {
        static CURRENT: CsrfToken;
    }

    /// The token of the request being handled, if `forgery_protection` runs
    /// in `token` mode. Used by the Tera functions.
    #[must_use]
    pub fn current_token() -> Option<CsrfToken> {
        CURRENT.try_with(Clone::clone).ok()
    }

    impl CsrfToken {
        pub(super) fn new(raw: [u8; TOKEN_LEN], config: &ForgeryProtection, secure: bool) -> Self {
            Self(Arc::new(Inner {
                raw,
                field: config.field.clone(),
                header: config.header.clone(),
                secure,
                used: AtomicBool::new(false),
            }))
        }

        /// A masked copy of the token, safe to embed in a page.
        #[must_use]
        pub fn masked(&self) -> String {
            self.0.used.store(true, Ordering::Relaxed);
            let mut out = [0u8; TOKEN_LEN * 2];
            rand::rng().fill_bytes(&mut out[..TOKEN_LEN]);
            for i in 0..TOKEN_LEN {
                out[TOKEN_LEN + i] = out[i] ^ self.0.raw[i];
            }
            URL_SAFE_NO_PAD.encode(out)
        }

        /// The form field name the middleware reads.
        #[must_use]
        pub fn field(&self) -> &str {
            &self.0.field
        }

        /// The request header the middleware reads.
        #[must_use]
        pub fn header(&self) -> &str {
            &self.0.header
        }

        /// `Set-Cookie` with a masked token for a client that reads it from a
        /// cookie.
        pub(crate) fn xsrf_cookie(&self) -> Option<HeaderValue> {
            let options = CookieOptions {
                secure: self.0.secure,
                max_age: None,
            };
            let mut cookie = options.cookie(XSRF_COOKIE, self.masked());
            cookie.set_http_only(false);
            HeaderValue::from_str(&cookie.to_string()).ok()
        }

        /// Whether `candidate` (a value from [`masked`](Self::masked)) matches
        /// this token. Constant-time.
        #[must_use]
        pub fn verify(&self, candidate: &str) -> bool {
            let Ok(bytes) = URL_SAFE_NO_PAD.decode(candidate.trim()) else {
                return false;
            };
            if bytes.len() != TOKEN_LEN * 2 {
                return false;
            }
            let mut diff = 0u8;
            for i in 0..TOKEN_LEN {
                diff |= (bytes[i] ^ bytes[TOKEN_LEN + i]) ^ self.0.raw[i];
            }
            diff == 0
        }
    }

    impl<S: Send + Sync> FromRequestParts<S> for CsrfToken {
        type Rejection = Error;

        async fn from_request_parts(
            parts: &mut Parts,
            _state: &S,
        ) -> std::result::Result<Self, Self::Rejection> {
            parts.extensions.get::<Self>().cloned().ok_or_else(|| {
                Error::Message(
                    "CsrfToken needs `server.middlewares.forgery_protection` with `mode: token`"
                        .to_string(),
                )
            })
        }
    }

    fn decode_raw(value: &str) -> Option<[u8; TOKEN_LEN]> {
        URL_SAFE_NO_PAD.decode(value).ok()?.try_into().ok()
    }

    fn content_type(req: &Request) -> &str {
        req.headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    }

    /// The token the request carries: a header, else the form field.
    /// Returns the request rebuilt around its (possibly buffered) body.
    async fn submitted(
        settings: &Settings,
        req: Request,
    ) -> std::result::Result<(Option<String>, Request), Box<Response>> {
        if let Some(value) = [settings.config.header.as_str(), XSRF_HEADER]
            .iter()
            .find_map(|name| req.headers().get(*name))
            .and_then(|v| v.to_str().ok())
        {
            return Ok((Some(value.to_string()), req));
        }
        let ctype = content_type(&req).to_ascii_lowercase();
        let is_form = ctype.starts_with("application/x-www-form-urlencoded");
        let is_multipart = ctype.starts_with("multipart/form-data");
        if !is_form && !is_multipart {
            return Ok((None, req));
        }

        // The body is read here, before any per-route `DefaultBodyLimit`, so
        // the app-wide `limit_payload` caps it. Larger uploads send the token
        // in the header instead (or are exempt).
        let (parts, body) = req.into_parts();
        let bytes = axum::body::to_bytes(body, settings.body_limit)
            .await
            .map_err(|err| {
                let too_large = err.into_inner().is::<http_body_util::LengthLimitError>();
                let (status, code, text) = if too_large {
                    (
                        StatusCode::PAYLOAD_TOO_LARGE,
                        "payload_too_large",
                        "request body is too large",
                    )
                } else {
                    (
                        StatusCode::BAD_REQUEST,
                        "bad_request",
                        "could not read the request body",
                    )
                };
                Box::new(Error::CustomError(status, ErrorDetail::new(code, text)).into_response())
            })?;
        let field = settings.config.field.as_str();
        let found = if is_form {
            url::form_urlencoded::parse(&bytes)
                .find(|(k, _)| k == field)
                .map(|(_, v)| v.into_owned())
        } else {
            multipart_field(&parts, bytes.clone(), field).await
        };
        Ok((found, Request::from_parts(parts, Body::from(bytes))))
    }

    async fn multipart_field(parts: &Parts, bytes: Bytes, field: &str) -> Option<String> {
        let mut req = Request::new(Body::from(bytes));
        if let Some(ctype) = parts.headers.get(header::CONTENT_TYPE) {
            req.headers_mut()
                .insert(header::CONTENT_TYPE, ctype.clone());
        }
        // The body is already read within `body_limit`. Without this,
        // `Multipart` would apply axum's own 2 MiB default to the copy.
        let field = field.to_string();
        DefaultBodyLimit::disable()
            .layer(tower::service_fn(move |req: Request| {
                let field = field.clone();
                async move { Ok::<_, Infallible>(find_part(req, &field).await) }
            }))
            .oneshot(req)
            .await
            .ok()
            .flatten()
    }

    async fn find_part(req: Request, field: &str) -> Option<String> {
        let mut multipart = Multipart::from_request(req, &()).await.ok()?;
        while let Ok(Some(part)) = multipart.next_field().await {
            if part.name() == Some(field) {
                return part.text().await.ok();
            }
        }
        None
    }

    pub struct CheckToken(pub Settings);

    impl Step for CheckToken {
        fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
            Box::pin(check(&self.0, req, next))
        }
    }

    async fn check(settings: &Settings, req: Request, next: Next<'_>) -> Response {
        if let Some(refused) = refuse_cross_site(&settings.config, &req) {
            return refused;
        }
        let jar = SignedCookies::from_headers(
            req.headers(),
            settings.key.clone(),
            settings.options.clone(),
        );
        let existing = jar
            .get(&settings.cookie)
            .and_then(|c| decode_raw(c.value()));
        let raw = existing.unwrap_or_else(|| {
            let mut raw = [0u8; TOKEN_LEN];
            rand::rng().fill_bytes(&mut raw);
            raw
        });
        let token = CsrfToken::new(raw, &settings.config, settings.options.secure);

        let mut req = req;
        if is_unsafe(req.method()) && !settings.config.is_exempt(req.uri().path()) {
            let (candidate, rebuilt) = match submitted(settings, req).await {
                Ok(found) => found,
                Err(res) => return *res,
            };
            req = rebuilt;
            let valid = existing.is_some() && candidate.is_some_and(|c| token.verify(&c));
            if !valid {
                tracing::warn!(
                    method = %req.method(),
                    path = req.uri().path(),
                    "forgery_protection: missing or invalid authenticity token"
                );
                return refuse(
                    "invalid_authenticity_token",
                    "the authenticity token is missing or invalid",
                );
            }
        }

        req.extensions_mut().insert(token.clone());
        let res = CURRENT.scope(token.clone(), next.run(req)).await;

        if existing.is_none() && token.0.used.load(Ordering::Relaxed) {
            let cookie = settings
                .options
                .cookie(settings.cookie.clone(), URL_SAFE_NO_PAD.encode(raw));
            return (jar.add(cookie), res).into_response();
        }
        res
    }
}

/// Tera functions for `token` mode: `csrf_token()`, `csrf_field()` and
/// `csrf_meta_tags()`. Registered on every Loco Tera instance; they fail to
/// render outside a request protected in `token` mode.
#[cfg(feature = "auth")]
pub(crate) mod tera_functions {
    use tera::{Kwargs, State, TeraResult, Value};

    use super::{current_token, CsrfToken};

    fn token() -> TeraResult<CsrfToken> {
        current_token().ok_or_else(|| {
            tera::Error::message(
                "csrf functions need `server.middlewares.forgery_protection` with `mode: token`",
            )
        })
    }

    fn escape(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('"', "&quot;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    #[allow(clippy::needless_pass_by_value)]
    fn csrf_token(_: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        Ok(Value::from(token()?.masked()))
    }

    #[allow(clippy::needless_pass_by_value)]
    fn csrf_field(_: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        let token = token()?;
        Ok(Value::safe_string(&format!(
            r#"<input type="hidden" name="{}" value="{}">"#,
            escape(token.field()),
            token.masked()
        )))
    }

    #[allow(clippy::needless_pass_by_value)]
    fn csrf_meta_tags(_: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        let token = token()?;
        Ok(Value::safe_string(&format!(
            r#"<meta name="csrf-param" content="{}"><meta name="csrf-token" content="{}">"#,
            escape(token.field()),
            token.masked()
        )))
    }

    pub fn register(tera: &mut tera::Tera) {
        tera.register_function("csrf_token", csrf_token);
        tera.register_function("csrf_field", csrf_field);
        tera.register_function("csrf_meta_tags", csrf_meta_tags);
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (k, v) in pairs {
            map.insert(
                header::HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        map
    }

    #[test]
    fn defaults() {
        let config = ForgeryProtection::default();
        assert!(config.enable);
        assert_eq!(config.mode, Mode::Header);
        assert_eq!(config.field, DEFAULT_FIELD);
        assert_eq!(config.header, DEFAULT_HEADER);
        assert_eq!(config.cookie, DEFAULT_COOKIE);
        assert!(config.exempt.is_empty());
    }

    #[test]
    fn only_unsafe_methods_are_checked() {
        assert!(!is_unsafe(&Method::GET));
        assert!(!is_unsafe(&Method::HEAD));
        assert!(!is_unsafe(&Method::OPTIONS));
        assert!(is_unsafe(&Method::POST));
        assert!(is_unsafe(&Method::PUT));
        assert!(is_unsafe(&Method::PATCH));
        assert!(is_unsafe(&Method::DELETE));
    }

    #[test]
    fn cross_site_detection() {
        let cross = |h: &[(&str, &str)]| is_cross_site(&headers(h), &[]);
        assert!(!cross(&[]));
        assert!(!cross(&[("sec-fetch-site", "same-origin")]));
        assert!(!cross(&[("sec-fetch-site", "none")]));
        assert!(cross(&[("sec-fetch-site", "cross-site")]));
        assert!(cross(&[("sec-fetch-site", "same-site")]));
        assert!(!cross(&[
            ("origin", "https://app.test"),
            ("host", "app.test")
        ]));
        assert!(!cross(&[
            ("origin", "http://localhost:5150"),
            ("host", "localhost:5150")
        ]));
        assert!(cross(&[
            ("origin", "https://evil.test"),
            ("host", "app.test")
        ]));
        assert!(cross(&[("origin", "null"), ("host", "app.test")]));
        // Host case and a default port do not matter; a different port does.
        assert!(!cross(&[
            ("origin", "https://App.Test"),
            ("host", "app.test:443")
        ]));
        assert!(!cross(&[
            ("origin", "http://app.test:80"),
            ("host", "APP.test")
        ]));
        assert!(cross(&[
            ("origin", "https://app.test:8443"),
            ("host", "app.test")
        ]));
        assert!(cross(&[("origin", "https://app.test")]));
    }

    #[test]
    fn trusted_origins_pass() {
        let trusted = vec!["https://admin.test/".to_string()];
        assert!(!is_cross_site(
            &headers(&[
                ("sec-fetch-site", "same-site"),
                ("origin", "https://admin.test")
            ]),
            &trusted
        ));
        assert!(!is_cross_site(
            &headers(&[("origin", "https://ADMIN.test:443"), ("host", "app.test")]),
            &trusted
        ));
        assert!(is_cross_site(
            &headers(&[
                ("sec-fetch-site", "cross-site"),
                ("origin", "https://evil.test")
            ]),
            &trusted
        ));
    }

    #[test]
    fn exempt_prefixes() {
        let config = ForgeryProtection {
            exempt: vec!["/api/webhooks/".to_string()],
            ..Default::default()
        };
        assert!(config.is_exempt("/api/webhooks/github"));
        assert!(!config.is_exempt("/api/posts"));
    }

    #[test]
    fn mode_from_yaml() {
        let config: ForgeryProtection =
            serde_yaml::from_str("enable: true\nmode: token\nexempt: [/hooks/]").unwrap();
        assert!(config.enable);
        assert_eq!(config.mode, Mode::Token);
        assert_eq!(config.exempt, vec!["/hooks/".to_string()]);
    }

    #[test]
    fn a_prefix_of_every_path_is_refused() {
        for exempt in ["['']", "[/]", "[/api/, '']", "[api/]", "[null]"] {
            let config = serde_yaml::from_str::<ForgeryProtection>(&format!("exempt: {exempt}"));
            assert!(config.is_err(), "{exempt}");
        }
    }

    #[cfg(feature = "auth")]
    #[test]
    fn masked_tokens_differ_and_verify() {
        let token = token::CsrfToken::new([7u8; 32], &ForgeryProtection::default(), false);
        let a = token.masked();
        let b = token.masked();
        assert_ne!(a, b);
        assert!(token.verify(&a));
        assert!(token.verify(&b));
        assert!(!token.verify("nope"));
        let other = token::CsrfToken::new([8u8; 32], &ForgeryProtection::default(), false);
        assert!(!other.verify(&a));
    }
}
