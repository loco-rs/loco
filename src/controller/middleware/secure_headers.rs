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
    config::distance,
    controller::middleware::{
        steps::{self, Enter, Next, Step},
        MiddlewareLayer,
    },
    Error, Result,
};

/// Headers a browser knows, to tell a misspelled override from the app's own
/// header.
const KNOWN: &[&str] = &[
    "Cache-Control",
    "Clear-Site-Data",
    "Content-Security-Policy",
    "Content-Security-Policy-Report-Only",
    "Content-Type",
    "Cross-Origin-Embedder-Policy",
    "Cross-Origin-Embedder-Policy-Report-Only",
    "Cross-Origin-Opener-Policy",
    "Cross-Origin-Opener-Policy-Report-Only",
    "Cross-Origin-Resource-Policy",
    "Document-Isolation-Policy",
    "Document-Isolation-Policy-Report-Only",
    "Document-Policy",
    "Document-Policy-Report-Only",
    "Expect-CT",
    "Feature-Policy",
    "Integrity-Policy",
    "Integrity-Policy-Report-Only",
    "Origin-Agent-Cluster",
    "Permissions-Policy",
    "Permissions-Policy-Report-Only",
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

/// Words that stand for one security header, whatever is around them.
const TELLING: &[(&str, &str)] = &[
    ("csp", "Content-Security-Policy"),
    ("embedder", "Cross-Origin-Embedder-Policy"),
    ("frame", "X-Frame-Options"),
    ("hsts", "Strict-Transport-Security"),
    ("nosniff", "X-Content-Type-Options"),
    ("opener", "Cross-Origin-Opener-Policy"),
    ("permissions", "Permissions-Policy"),
    ("referrer", "Referrer-Policy"),
    ("sniff", "X-Content-Type-Options"),
    ("strict", "Strict-Transport-Security"),
    ("transport", "Strict-Transport-Security"),
    ("xss", "X-XSS-Protection"),
];

/// The names in `overrides` that were most likely meant as a known header,
/// each with that header. They would do nothing, silently. Not when the known
/// one is set as well: then the name is the app's own.
pub(crate) fn resembling(
    overrides: &BTreeMap<String, String>,
) -> impl Iterator<Item = (&str, &'static str)> {
    let set = |known: &str| {
        overrides
            .keys()
            .any(|name| name.eq_ignore_ascii_case(known))
    };
    overrides
        .keys()
        .filter(|name| !KNOWN.iter().any(|known| known.eq_ignore_ascii_case(name)))
        .filter_map(|name| Some((name.as_str(), meant(name)?)))
        .filter(move |(_, known)| !set(known))
}

/// The known header that `name`, which is not one, looks like: nearly the same
/// letters, half of the words and at least two, or a [`TELLING`] word.
fn meant(name: &str) -> Option<&'static str> {
    let words = |name: &str| -> Vec<String> {
        name.split(['-', '_'])
            .map(str::to_ascii_lowercase)
            .filter(|word| !word.is_empty() && word != "x")
            .collect()
    };
    let same = |a: &str, b: &str| distance(a, b) <= a.len().min(b.len()) / 6;
    let written = words(name);
    let letters = written.concat();

    let spelled = KNOWN
        .iter()
        .map(|known| (distance(&letters, &words(known).concat()), *known))
        .filter(|(distance, known)| {
            let share = if known.len() < 20 { 6 } else { 4 };
            *distance <= known.len() / share
        })
        .min_by_key(|(distance, _)| *distance);
    if let Some((_, known)) = spelled {
        return Some(known);
    }
    let shared = KNOWN
        .iter()
        // `CDN-Cache-Control` and the like are headers too.
        .filter(|known| **known != "Cache-Control")
        .filter_map(|known| {
            let all = words(known);
            let found = all
                .iter()
                .filter(|word| written.iter().any(|own| same(own, word)))
                .count();
            (found >= 2 && found * 2 >= all.len()).then(|| (found * 100 / all.len(), *known))
        })
        // The first of the best.
        .rev()
        .max_by_key(|(share, _)| *share);
    shared.map(|(_, known)| known).or_else(|| {
        let telling = |(word, _): &&(&str, &str)| written.iter().any(|own| same(own, word));
        TELLING.iter().find(telling).map(|(_, known)| *known)
    })
}

const HSTS: &str = "Strict-Transport-Security";

/// How long a browser keeps to https, as an HSTS header says it.
fn hsts_seconds(value: &str) -> Option<u64> {
    value.split(';').find_map(|directive| {
        let (name, seconds) = directive.split_once('=')?;
        let seconds = seconds.trim().trim_matches('"');
        name.trim()
            .eq_ignore_ascii_case("max-age")
            .then(|| seconds.parse().ok())?
    })
}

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
/// An override may have any name, but one that looks like a known security
/// header (`Strict-Transport-Policy`, `HSTS`) does not load. If such a name is
/// a header of your own, set the known one as well.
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
    /// Whether no header that protects something is sent.
    pub(crate) fn protects_nothing(&self) -> bool {
        let protects = |name: &String| {
            KNOWN
                .iter()
                .filter(|known| !matches!(**known, "Cache-Control" | "Content-Type"))
                .any(|known| known.eq_ignore_ascii_case(name))
        };
        self.preset == "empty"
            && !self
                .overrides
                .iter()
                .flatten()
                .any(|(name, _)| protects(name))
    }

    /// Whether an override tells browsers to forget https.
    pub(crate) fn turns_hsts_off(&self) -> bool {
        self.overrides
            .iter()
            .flatten()
            .any(|(name, value)| name.eq_ignore_ascii_case(HSTS) && hsts_seconds(value) == Some(0))
    }

    /// Converts the configuration into a list of headers.
    ///
    /// Applies the preset headers and any custom overrides. Their text stays
    /// for the life of the process: a copy of static text counts nothing,
    /// where the copies of shared text all count in one place.
    pub(crate) fn as_headers(&self) -> Result<Vec<(HeaderName, HeaderValue)>> {
        let mut pairs = BTreeMap::new();
        if let Some(overrides) = &self.overrides {
            for (key, value) in overrides {
                if let Some(twin) = pairs
                    .keys()
                    .find(|set: &&&String| set.eq_ignore_ascii_case(key))
                {
                    return Err(Error::Message(format!(
                        "secure_headers.overrides: `{twin}` and `{key}` are the same header; \
                         write it once"
                    )));
                }
                if key.eq_ignore_ascii_case(HSTS) && hsts_seconds(value).is_none() {
                    return Err(Error::Message(format!(
                        "secure_headers.overrides: `{key}` has no `max-age=<seconds>`, so a \
                         browser ignores it"
                    )));
                }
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

    #[test]
    fn a_name_that_looks_like_a_known_header_is_told_from_the_app_s_own() {
        for (name, known) in [
            ("Strict-Transport-Policy", "Strict-Transport-Security"),
            ("StrictTransportSecurity", "Strict-Transport-Security"),
            ("strict_transport_security", "Strict-Transport-Security"),
            ("Strct-Trnsprt-Scrty", "Strict-Transport-Security"),
            ("Transport-Security", "Strict-Transport-Security"),
            ("Transport-Policy", "Strict-Transport-Security"),
            ("X-HSTS", "Strict-Transport-Security"),
            ("Security-Policy", "Content-Security-Policy"),
            ("CSP", "Content-Security-Policy"),
            ("Frame-Options", "X-Frame-Options"),
            ("X-Frame-Policy", "X-Frame-Options"),
            ("Content-Type-Options", "X-Content-Type-Options"),
            ("X-No-Sniff", "X-Content-Type-Options"),
            ("Referer-Policy", "Referrer-Policy"),
            ("Referrer", "Referrer-Policy"),
            ("Permission-Policy", "Permissions-Policy"),
            ("Cross-Origin-Opener", "Cross-Origin-Opener-Policy"),
            ("XSS-Protection", "X-XSS-Protection"),
        ] {
            assert_eq!(meant(name), Some(known), "{name}");
        }
        for name in [
            "X-My-Header",
            "X-Report-Id",
            "X-Robots-Tag",
            "X-Api-Version",
            "X-App-Policy",
            "X-Flame-Graph",
            "X-Region",
            "any-header",
            "foo",
            "Access-Control-Max-Age",
            "CDN-Cache-Control",
            "Content-Language",
            "Link",
            "NEL",
            "Permit",
            "Server",
            "Surrogate-Control",
            "Timing-Allow-Origin",
            "Vary",
        ] {
            assert_eq!(meant(name), None, "{name}");
        }
        let overrides = |names: &[&str]| -> BTreeMap<String, String> {
            let header = |name: &&str| (name.to_string(), "a".to_string());
            names.iter().map(header).collect()
        };
        let own = overrides(&["X-Frame-Id", "x-frame-options", "X-CONTENT-TYPE-OPTIONS"]);
        assert_eq!(resembling(&own).count(), 0);
        let wrong = overrides(&["X-Frame-Id", "X-My-Header"]);
        let found: Vec<_> = resembling(&wrong).collect();
        assert_eq!(found, [("X-Frame-Id", "X-Frame-Options")]);
    }

    #[test]
    fn an_override_that_undoes_a_header_is_refused() {
        for (overrides, named) in [
            (
                "{Strict-Transport-Security: max-age=9, STRICT-TRANSPORT-SECURITY: max-age=0}",
                "same header",
            ),
            ("{X-Mine: a, x-mine: b}", "same header"),
            ("{Strict-Transport-Security: max-gae=9}", "max-age"),
            ("{strict-transport-security: max-age=}", "max-age"),
            ("{strict-transport-security: ''}", "max-age"),
        ] {
            let config: SecureHeader =
                serde_yaml::from_str(&format!("overrides: {overrides}")).unwrap();
            let err = SecureHeaders::new(&config).unwrap_err().to_string();
            assert!(err.contains(named), "{err}");
        }
        for value in ["max-age=0", "includeSubDomains; Max-Age = \"63072000\""] {
            let config = SecureHeader {
                overrides: Some([(HSTS.to_string(), value.to_string())].into()),
                ..SecureHeader::default()
            };
            SecureHeaders::new(&config).unwrap();
        }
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
