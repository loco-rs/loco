//! Sets secure headers for your backend to promote security-by-default.
//!
//! This middleware applies secure HTTP headers, providing pre-defined presets
//! (e.g., "github") and the ability to override or define custom headers.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, OnceLock},
    task::{Context, Poll},
};

use axum::{
    body::Body,
    http::{
        header::{Entry, STRICT_TRANSPORT_SECURITY},
        HeaderName, HeaderValue, Request,
    },
    response::Response,
    Router as AXRouter,
};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json;
use tower::{Layer, Service};

use crate::{
    app::AppContext,
    controller::middleware::{
        steps::{self, Enter, Next, Step},
        MiddlewareLayer,
    },
    Error, Result,
};

/// Security headers a browser knows, to tell a misspelled override from the
/// app's own header.
pub(crate) const KNOWN: &[&str] = &[
    "Cache-Control",
    "Clear-Site-Data",
    "Content-Security-Policy",
    "Content-Security-Policy-Report-Only",
    "Cross-Origin-Embedder-Policy",
    "Cross-Origin-Embedder-Policy-Report-Only",
    "Cross-Origin-Opener-Policy",
    "Cross-Origin-Opener-Policy-Report-Only",
    "Cross-Origin-Resource-Policy",
    "Expect-CT",
    "Feature-Policy",
    "Origin-Agent-Cluster",
    "Permissions-Policy",
    "Referrer-Policy",
    "Report-To",
    "Reporting-Endpoints",
    "Strict-Transport-Security",
    "X-Content-Type-Options",
    "X-DNS-Prefetch-Control",
    "X-Download-Options",
    "X-Frame-Options",
    "X-Permitted-Cross-Domain-Policies",
    "X-XSS-Protection",
];

static PRESETS: OnceLock<HashMap<String, BTreeMap<String, String>>> = OnceLock::new();
fn get_presets() -> &'static HashMap<String, BTreeMap<String, String>> {
    PRESETS.get_or_init(|| {
        let json_data = include_str!("secure_headers.json");
        serde_json::from_str(json_data).unwrap()
    })
}
/// Sets a predefined or custom set of secure headers.
///
/// Without a `secure_headers` block the `rails` preset is on, in every
/// environment: the default headers of a Rails app (`X-Frame-Options`,
/// `X-Content-Type-Options`, `X-Permitted-Cross-Domain-Policies`,
/// `Referrer-Policy` and `X-XSS-Protection: 0`). `enable: false` turns it off.
///
/// A block that names no preset uses `github`, which adds a
/// Content-Security-Policy and HSTS. Its values are derived from the
/// [secure_headers](https://github.com/github/secure_headers) Ruby
/// library which Github (and originally Twitter) use.
///
/// To use a preset, in your `config/development.yaml`:
///
/// ```yaml
/// middlewares:
///   secure_headers:
///     preset: github
/// ```
///
/// You can also override individual headers on a given preset:
///
/// ```yaml
/// middlewares:
///   secure_headers:
///     preset: github
///     overrides:
///       foo: bar
/// ```
///
/// Or start from scratch:
///
///```yaml
/// middlewares:
///   secure_headers:
///     preset: empty
///     overrides:
///       one: two
/// ```
///
/// To support `htmx`, You can add the following override, to allow some inline
/// running of scripts:
///
/// ```yaml
/// secure_headers:
///     preset: github
///     overrides:
///         # this allows you to use HTMX, and has unsafe-inline. Remove or consider in production
///         "Content-Security-Policy": "default-src 'self' https:; font-src 'self' https: data:; img-src 'self' https: data:; object-src 'none'; script-src 'unsafe-inline' 'self' https:; style-src 'self' https: 'unsafe-inline'"
/// ```
///
/// For the list of presets and their content look at [secure_headers.json](https://github.com/loco-rs/loco/blob/master/src/controller/middleware/secure_headers.rs)
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SecureHeader {
    /// On unless set to `false`.
    #[serde(default = "default_enable")]
    pub enable: bool,
    #[serde(default = "default_preset")]
    pub preset: String,
    #[serde(default)]
    pub overrides: Option<BTreeMap<String, String>>,
}

impl Default for SecureHeader {
    fn default() -> Self {
        super::defaults()
    }
}

const fn default_enable() -> bool {
    true
}

fn default_preset() -> String {
    "github".to_string()
}

impl MiddlewareLayer for SecureHeader {
    /// Returns the name of the middleware
    fn name(&self) -> &'static str {
        "secure_headers"
    }

    /// Returns whether the middleware is enabled or not
    fn is_enabled(&self) -> bool {
        self.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    /// Applies the secure headers layer to the application router
    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        Ok(Some(Box::new(SecureHeaders::new(self)?)))
    }

    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

impl SecureHeader {
    /// Converts the configuration into a list of headers.
    ///
    /// Applies the preset headers and any custom overrides. Their text stays
    /// for the life of the process: a copy of static text counts nothing,
    /// where the copies of shared text all count in one place.
    fn as_headers(&self) -> Result<Vec<(HeaderName, HeaderValue)>> {
        let mut pairs = BTreeMap::new();
        if let Some(overrides) = &self.overrides {
            for (key, value) in overrides {
                pairs.insert(key, value);
            }
        }

        let preset = &self.preset;
        let p = get_presets().get(preset).ok_or_else(|| {
            Error::Message(format!(
                "secure_headers: a preset named `{preset}` does not exist"
            ))
        })?;

        for (key, value) in p {
            // `x-frame-options` overrides `X-Frame-Options`.
            if pairs.keys().any(|set| set.eq_ignore_ascii_case(key)) {
                continue;
            }
            pairs.insert(key, value);
        }
        let mut headers = Vec::with_capacity(pairs.len());
        for (key, value) in pairs {
            let name = HeaderName::from_bytes(key.as_bytes()).map_err(Box::from)?;
            HeaderValue::from_str(value).map_err(Box::from)?;
            headers.push((
                HeaderName::from_static(name.as_str().to_owned().leak()),
                HeaderValue::from_static(value.clone().leak()),
            ));
        }
        Ok(headers)
    }
}

/// The [`SecureHeaders`] layer which wraps around the service and injects
/// security headers
/// Headers that the steps around this one, and the server, add to a response:
/// `x-powered-by`, `x-request-id`, `vary`, `date`.
const ADDED_AFTER: usize = 4;

#[derive(Clone, Debug)]
pub struct SecureHeaders {
    headers: Arc<[(HeaderName, HeaderValue)]>,
}

impl SecureHeaders {
    /// Creates a new [`SecureHeaders`] instance with the provided
    /// configuration.
    ///
    /// # Errors
    /// Returns an error if any header values are invalid.
    pub fn new(config: &SecureHeader) -> Result<Self> {
        Ok(Self {
            headers: config.as_headers()?.into(),
        })
    }

    /// Adds each header `response` does not have. Over plain http that is all
    /// but HSTS, which a browser takes from https only, as in Rails.
    fn add_to(&self, response: &mut Response, plain_http: bool) {
        let headers = response.headers_mut();
        // A map that grows moves every header it has.
        headers.reserve(self.headers.len() + ADDED_AFTER);
        for (k, v) in &*self.headers {
            if plain_http && *k == STRICT_TRANSPORT_SECURITY {
                continue;
            }
            if let Entry::Vacant(place) = headers.entry(k) {
                place.insert(v.clone());
            }
        }
    }
}

/// Whether the proxy says that the client asked over plain http. Only this
/// client's own answer depends on it, so there is nothing to forge.
fn came_over_http(request: &Request<Body>) -> bool {
    request
        .headers()
        .get("x-forwarded-proto")
        .and_then(|proto| proto.to_str().ok())
        .and_then(|proto| proto.split(',').next())
        .is_some_and(|proto| proto.trim().eq_ignore_ascii_case("http"))
}

impl Step for SecureHeaders {
    fn enter(&self, request: &mut Request<Body>) -> Enter {
        if came_over_http(request) {
            Enter::Around
        } else {
            Enter::Leave(None)
        }
    }

    fn leave(&self, _: Option<HeaderValue>, response: &mut Response) {
        self.add_to(response, false);
    }

    fn call<'a>(&'a self, request: Request<Body>, next: Next<'a>) -> BoxFuture<'a, Response> {
        Box::pin(async move {
            let mut response = next.run(request).await;
            self.add_to(&mut response, true);
            response
        })
    }
}

impl<S> Layer<S> for SecureHeaders {
    type Service = SecureHeadersMiddleware<S>;

    /// Wraps the provided service with the secure headers middleware.
    fn layer(&self, inner: S) -> Self::Service {
        SecureHeadersMiddleware {
            inner,
            layer: self.clone(),
        }
    }
}

/// The secure headers middleware
#[derive(Clone, Debug)]
#[must_use]
pub struct SecureHeadersMiddleware<S> {
    inner: S,
    layer: SecureHeaders,
}

impl<S> Service<Request<Body>> for SecureHeadersMiddleware<S>
where
    S: Service<Request<Body>, Response = Response> + Send + 'static,
    S::Future: Send + 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = BoxFuture<'static, Result<Self::Response, Self::Error>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<Body>) -> Self::Future {
        let layer = self.layer.clone();
        let plain_http = came_over_http(&request);
        let future = self.inner.call(request);
        Box::pin(async move {
            let mut response: Response = future.await?;
            layer.add_to(&mut response, plain_http);
            Ok(response)
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::controller::format;
    use axum::{
        body::Body,
        http::{header::CONTENT_SECURITY_POLICY, HeaderMap, HeaderValue, Method, Response},
        routing::get,
        Router,
    };
    use insta::assert_debug_snapshot;
    use tower::ServiceExt;

    use super::*;
    fn normalize_headers(headers: &HeaderMap) -> BTreeMap<String, String> {
        headers
            .iter()
            .map(|(k, v)| {
                let key = k.to_string();
                let value = v.to_str().unwrap_or("").to_string();
                (key, value)
            })
            .collect()
    }
    #[tokio::test]
    async fn hsts_is_not_sent_to_a_client_on_plain_http() {
        let config = SecureHeader {
            enable: true,
            preset: "github".to_string(),
            overrides: None,
        };
        let layer = SecureHeaders::new(&config).unwrap();
        for app in [
            Router::new()
                .route("/", get(|| async {}))
                .layer(layer.clone()),
            Router::new()
                .route("/", get(|| async {}))
                .layer(steps::Steps::new(vec![Box::new(layer)])),
        ] {
            for (proto, sent) in [
                (None, true),
                (Some("https"), true),
                (Some("http"), false),
                (Some("HTTP, https"), false),
            ] {
                let mut request = Request::builder().uri("/");
                if let Some(proto) = proto {
                    request = request.header("x-forwarded-proto", proto);
                }
                let response = app
                    .clone()
                    .oneshot(request.body(Body::empty()).unwrap())
                    .await
                    .unwrap();
                let headers = response.headers();
                assert_eq!(
                    headers.contains_key(STRICT_TRANSPORT_SECURITY),
                    sent,
                    "{proto:?}"
                );
                assert!(headers.contains_key("x-frame-options"), "{proto:?}");
            }
        }
    }

    #[tokio::test]
    async fn can_set_headers() {
        let config = SecureHeader {
            enable: true,
            preset: "github".to_string(),
            overrides: None,
        };
        let app = Router::new()
            .route("/", get(|| async {}))
            .layer(SecureHeaders::new(&config).unwrap());

        let req = Request::builder()
            .uri("/")
            .method(Method::GET)
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(req).await.unwrap();
        assert_debug_snapshot!(normalize_headers(response.headers()));
    }

    #[test]
    fn the_header_map_grows_once() {
        let layer = SecureHeaders::new(&SecureHeader::default()).unwrap();
        let mut response = axum::response::IntoResponse::into_response("text");
        layer.add_to(&mut response, false);
        let headers = response.headers();
        assert!(headers.capacity() >= headers.len() + ADDED_AFTER);
    }

    #[tokio::test]
    async fn can_override_headers() {
        let mut overrides = BTreeMap::new();
        overrides.insert("X-Download-Options".to_string(), "foobar".to_string());
        overrides.insert("New-Header".to_string(), "baz".to_string());

        let config = SecureHeader {
            enable: true,
            preset: "github".to_string(),
            overrides: Some(overrides),
        };
        let app = Router::new()
            .route("/", get(|| async {}))
            .layer(SecureHeaders::new(&config).unwrap());

        let req = Request::builder()
            .uri("/")
            .method(Method::GET)
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(req).await.unwrap();
        assert_debug_snapshot!(normalize_headers(response.headers()));
    }

    #[tokio::test]
    async fn can_dynamically_override_headers() {
        let config = SecureHeader {
            enable: true,
            preset: "github".to_string(),
            overrides: None,
        };
        async fn handler() -> Result<Response<Body>> {
            let nonce = "random";
            let mut res: Response<Body> = format::template(
                "<style nonce='{{ nonce }}'></style>",
                serde_json::json!({"nonce": nonce}),
            )
            .unwrap();
            res.headers_mut().insert(
                CONTENT_SECURITY_POLICY, HeaderValue::from_str(
                    &format!("default-src 'self'; form-action 'self'; object-src 'none'; frame-ancestors 'none'; upgrade-insecure-requests; block-all-mixed-content; style-src 'self' 'nonce-{nonce}';")
                ).expect("cannot create a header value")
            );
            Ok(res)
        }
        let app = Router::new()
            .route("/", get(handler))
            .layer(SecureHeaders::new(&config).unwrap());

        let req = Request::builder()
            .uri("/")
            .method(Method::GET)
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(req).await.unwrap();
        let headers = normalize_headers(response.headers());
        assert_eq!(
            headers.get(&CONTENT_SECURITY_POLICY.to_string()).unwrap(),
            "default-src 'self'; form-action 'self'; object-src 'none'; frame-ancestors 'none'; upgrade-insecure-requests; block-all-mixed-content; style-src 'self' 'nonce-random';"
        )
    }

    #[tokio::test]
    async fn default_is_github_preset() {
        let config = SecureHeader::default();
        let app = Router::new()
            .route("/", get(|| async {}))
            .layer(SecureHeaders::new(&config).unwrap());

        let req = Request::builder()
            .uri("/")
            .method(Method::GET)
            .body(Body::empty())
            .unwrap();
        let response = app.oneshot(req).await.unwrap();
        assert_debug_snapshot!(normalize_headers(response.headers()));
    }
}
