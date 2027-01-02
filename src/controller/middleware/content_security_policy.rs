//! The `Content-Security-Policy` header, with a nonce per request: Rails'
//! `config.content_security_policy`.
//!
//! ```yaml
//! server:
//!   csp:
//!     default_src: [self, https]
//!     script_src: [self, https]
//!     object_src: [none]
//! ```
//!
//! or in code, for a policy that is computed:
//!
//! ```rust
//! use loco_rs::controller::middleware::content_security_policy::ContentSecurityPolicy;
//!
//! ContentSecurityPolicy::new()
//!     .default_src(["self", "https"])
//!     .script_src(["self", "https://cdn.example.com"]);
//! ```
//!
//! `self`, `none`, `https`, `data` and the other keywords are written without
//! quotes or colons. Every request gets a fresh nonce, which is added to
//! `script-src` (the directives in `nonce_directives`). A template puts it on
//! an inline script with `<script nonce="{{ csp_nonce() }}">`; a handler takes
//! it as [`CspNonce`]. A response that sets the header itself keeps its own.

use std::{borrow::Cow, fmt::Write as _};

use axum::{
    extract::{FromRequestParts, Request},
    http::{header, request::Parts, HeaderName, HeaderValue, StatusCode},
    response::Response,
    Router as AXRouter,
};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::{
    app::AppContext,
    controller::middleware::{
        steps::{self, Next, Step},
        MiddlewareLayer,
    },
    Error, Result,
};

tokio::task_local! {
    static CURRENT: CspNonce;
}

/// This request's nonce. As an argument of a handler it fails with a `500`
/// when no policy is configured, since an inline script would then carry a
/// nonce nobody checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CspNonce(pub String);

impl<S: Send + Sync> FromRequestParts<S> for CspNonce {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self> {
        parts.extensions.get::<Self>().cloned().ok_or_else(|| {
            Error::Message("there is no CSP nonce: `server.csp` is not configured".to_string())
        })
    }
}

macro_rules! directives {
    ($($(#[$doc:meta])* $name:ident => $header:literal,)*) => {
        /// The policy. See the [module docs](self).
        #[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
        #[serde(deny_unknown_fields)]
        pub struct ContentSecurityPolicy {
            $(
                $(#[$doc])*
                #[serde(default, skip_serializing_if = "Option::is_none")]
                pub $name: Option<Vec<String>>,
            )*
            /// Load `http:` resources over `https:`.
            #[serde(default)]
            pub upgrade_insecure_requests: bool,
            /// Where the browser posts violations.
            #[serde(default, skip_serializing_if = "Option::is_none")]
            pub report_uri: Option<String>,
            /// Report violations and block nothing.
            #[serde(default)]
            pub report_only: bool,
            /// The directives that get the nonce, by their name here. Default
            /// `[script_src]`. One the policy does not set gets none.
            #[serde(default = "default_nonce_directives")]
            pub nonce_directives: Vec<String>,
        }

        impl ContentSecurityPolicy {
            $(
                $(#[$doc])*
                #[must_use]
                pub fn $name<S: Into<String>>(
                    mut self,
                    sources: impl IntoIterator<Item = S>,
                ) -> Self {
                    self.$name = Some(sources.into_iter().map(Into::into).collect());
                    self
                }
            )*

            fn directives(&self) -> Vec<(&'static str, &'static str, &[String])> {
                let mut out = Vec::new();
                $(
                    if let Some(sources) = &self.$name {
                        out.push((stringify!($name), $header, sources.as_slice()));
                    }
                )*
                out
            }

            const NAMES: &'static [&'static str] = &[$(stringify!($name)),*];
        }
    };
}

directives! {
    /// The sources of everything without a directive of its own.
    default_src => "default-src",
    /// Where scripts load from.
    script_src => "script-src",
    /// Where styles load from.
    style_src => "style-src",
    /// Where images load from.
    img_src => "img-src",
    /// Where fonts load from.
    font_src => "font-src",
    /// What scripts may connect to (`fetch`, `WebSocket`).
    connect_src => "connect-src",
    /// Where audio and video load from.
    media_src => "media-src",
    /// Where plugins load from; `none` is the usual value.
    object_src => "object-src",
    /// What the page may frame.
    frame_src => "frame-src",
    /// Where workers and frames load from.
    child_src => "child-src",
    /// Where workers load from.
    worker_src => "worker-src",
    /// Where the web app manifest loads from.
    manifest_src => "manifest-src",
    /// What `<base>` may point at.
    base_uri => "base-uri",
    /// Where forms may post.
    form_action => "form-action",
    /// Who may frame the page.
    frame_ancestors => "frame-ancestors",
}

fn default_nonce_directives() -> Vec<String> {
    vec!["script_src".to_string()]
}

impl ContentSecurityPolicy {
    /// An empty policy: no header is sent until a directive is set.
    #[must_use]
    pub fn new() -> Self {
        Self {
            nonce_directives: default_nonce_directives(),
            ..Self::default()
        }
    }

    /// Posts violations to `uri`.
    #[must_use]
    pub fn report_uri(mut self, uri: impl Into<String>) -> Self {
        self.report_uri = Some(uri.into());
        self
    }

    /// Reports violations without blocking anything.
    #[must_use]
    pub const fn report_only(mut self) -> Self {
        self.report_only = true;
        self
    }

    /// Loads `http:` resources over `https:`.
    #[must_use]
    pub const fn upgrade_insecure_requests(mut self) -> Self {
        self.upgrade_insecure_requests = true;
        self
    }

    /// The directives that get the nonce (`["script_src", "style_src"]`).
    #[must_use]
    pub fn nonce_directives<S: Into<String>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
        self.nonce_directives = names.into_iter().map(Into::into).collect();
        self
    }

    /// Refuses what would be a different policy than the one written: a
    /// source that ends its directive, and an unknown nonce directive.
    fn check(&self) -> Result<()> {
        for (name, _, sources) in self.directives() {
            if let Some(source) = sources.iter().find(|s| {
                s.trim().is_empty() || s.contains([';', ',']) || s.contains(char::is_whitespace)
            }) {
                return Err(Error::Message(format!(
                    "server.csp.{name}: `{source}` is not one source; write each as its own item"
                )));
            }
            if let Some((source, word)) = sources.iter().find_map(|s| Some((s, misspelled(s)?))) {
                return Err(Error::Message(format!(
                    "server.csp.{name}: `{source}` is not a source: did you mean `{word}`? Write \
                     a host of that name with its scheme, `https://{source}`"
                )));
            }
        }
        if let Some(name) = self
            .nonce_directives
            .iter()
            .find(|name| !Self::NAMES.contains(&name.as_str()))
        {
            return Err(Error::Message(format!(
                "server.csp.nonce_directives: there is no directive `{name}`"
            )));
        }
        Ok(())
    }

    /// The header's value for a request with `nonce`.
    #[must_use]
    pub fn header_value(&self, nonce: &str) -> String {
        let mut out = String::new();
        for (name, header, sources) in self.directives() {
            if !out.is_empty() {
                out.push_str("; ");
            }
            out.push_str(header);
            for source in sources {
                let _ = write!(out, " {}", keyword(source));
            }
            if self.nonce_directives.iter().any(|n| n == name) {
                let _ = write!(out, " 'nonce-{nonce}'");
            }
        }
        if self.upgrade_insecure_requests {
            out.push_str(if out.is_empty() { "" } else { "; " });
            out.push_str("upgrade-insecure-requests");
        }
        if let Some(uri) = &self.report_uri
            && !out.is_empty()
        {
            let _ = write!(out, "; report-uri {uri}");
        }
        out
    }

    const fn header_name(&self) -> HeaderName {
        if self.report_only {
            header::CONTENT_SECURITY_POLICY_REPORT_ONLY
        } else {
            header::CONTENT_SECURITY_POLICY
        }
    }
}

/// The word that `source` is one slip away from, and is not. A browser would
/// take it for a host.
fn misspelled(source: &str) -> Option<&'static str> {
    let written = source
        .trim_matches(['\'', ':'])
        .replace('_', "-")
        .to_lowercase();
    let words = || KEYWORDS.iter().chain(SCHEMES);
    if words().any(|word| *word == written) {
        return None;
    }
    words()
        .find(|word| word.len() > 2 && crate::config::distance(&written, word) == 1)
        .copied()
}

const KEYWORDS: &[&str] = &[
    "self",
    "none",
    "unsafe-inline",
    "unsafe-eval",
    "unsafe-hashes",
    "strict-dynamic",
    "report-sample",
    "wasm-unsafe-eval",
];

const SCHEMES: &[&str] = &[
    "http",
    "https",
    "data",
    "mediastream",
    "blob",
    "filesystem",
    "ws",
    "wss",
];

/// `self` as `'self'`, `https` as `https:`: Rails' symbols.
fn keyword(source: &str) -> Cow<'_, str> {
    let word = source.replace('_', "-").to_lowercase();
    if KEYWORDS.contains(&word.as_str()) {
        Cow::Owned(format!("'{word}'"))
    } else if SCHEMES.contains(&word.as_str()) {
        Cow::Owned(format!("{word}:"))
    } else {
        Cow::Borrowed(source)
    }
}

/// The `content_security_policy` middleware: `server.csp`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Middleware {
    policy: Option<ContentSecurityPolicy>,
}

impl Middleware {
    /// Sends `policy`; `None` leaves the middleware off.
    #[must_use]
    pub const fn new(policy: Option<ContentSecurityPolicy>) -> Self {
        Self { policy }
    }
}

impl MiddlewareLayer for Middleware {
    fn name(&self) -> &'static str {
        "content_security_policy"
    }

    fn is_enabled(&self) -> bool {
        self.policy
            .as_ref()
            .is_some_and(|policy| !policy.header_value("").is_empty())
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        let Some(policy) = self.policy.clone() else {
            return Ok(None);
        };
        policy.check()?;
        // A value a header cannot hold is a config error now, not a missing
        // header later.
        HeaderValue::from_str(&policy.header_value("nonce"))
            .map_err(|err| Error::Message(format!("server.csp is not a header value: {err}")))?;
        Ok(Some(Box::new(SendPolicy(policy))))
    }

    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

struct SendPolicy(ContentSecurityPolicy);

impl Step for SendPolicy {
    fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        Box::pin(run(&self.0, req, next))
    }
}

async fn run(policy: &ContentSecurityPolicy, mut req: Request, next: Next<'_>) -> Response {
    let nonce = CspNonce(crate::hash::random_string(24));
    req.extensions_mut().insert(nonce.clone());
    let mut res = CURRENT.scope(nonce.clone(), next.run(req)).await;
    let own = res.headers().contains_key(header::CONTENT_SECURITY_POLICY)
        || res
            .headers()
            .contains_key(header::CONTENT_SECURITY_POLICY_REPORT_ONLY);
    // A `304` page keeps the nonce it was cached with, and its header.
    if !own
        && res.status() != StatusCode::NOT_MODIFIED
        && let Ok(value) = HeaderValue::from_str(&policy.header_value(&nonce.0))
    {
        res.headers_mut().insert(policy.header_name(), value);
    }
    res
}

/// The Tera functions `csp_nonce()` and `csp_meta_tag()`.
pub(crate) mod tera_functions {
    use tera::{Kwargs, State, TeraResult, Value};

    use super::CURRENT;

    fn nonce() -> String {
        CURRENT
            .try_with(|nonce| nonce.0.clone())
            .unwrap_or_default()
    }

    /// This request's nonce; empty without a policy.
    #[allow(clippy::unnecessary_wraps, clippy::needless_pass_by_value)]
    fn csp_nonce(_: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        Ok(Value::from(nonce()))
    }

    /// `<meta name="csp-nonce">`, which Turbo reads to run inline scripts.
    #[allow(clippy::unnecessary_wraps, clippy::needless_pass_by_value)]
    fn csp_meta_tag(_: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        let nonce = nonce();
        Ok(if nonce.is_empty() {
            Value::from("")
        } else {
            Value::safe_string(&format!(r#"<meta name="csp-nonce" content="{nonce}">"#))
        })
    }

    pub fn register(tera: &mut tera::Tera) {
        tera.register_function("csp_nonce", csp_nonce);
        tera.register_function("csp_meta_tag", csp_meta_tag);
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, routing::get};
    use tower::ServiceExt;

    use super::*;
    use crate::tests_cfg;

    fn policy() -> ContentSecurityPolicy {
        ContentSecurityPolicy::new()
            .default_src(["self", "https"])
            .script_src(["self", "https://cdn.example.com"])
            .object_src(["none"])
    }

    #[test]
    fn the_yaml_and_the_builder_say_the_same() {
        let yaml = "default_src: [self, https]\n\
                    script_src: [self, 'https://cdn.example.com']\n\
                    object_src: [none]\n";
        let parsed: ContentSecurityPolicy = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(parsed, policy());
        assert_eq!(
            parsed.header_value("abc"),
            "default-src 'self' https:; script-src 'self' https://cdn.example.com 'nonce-abc'; \
             object-src 'none'"
        );
        assert!(serde_yaml::from_str::<ContentSecurityPolicy>("scripts: [self]").is_err());
    }

    #[test]
    fn a_source_cannot_add_a_directive() {
        for source in ["self; script-src *", "a b", ""] {
            let policy = ContentSecurityPolicy::new().default_src([source]);
            assert!(policy.check().is_err(), "{source}");
        }
        for source in ["slef", "'slef'", "unsafe_inlin", "htps"] {
            let policy = ContentSecurityPolicy::new().default_src([source]);
            let err = policy.check().unwrap_err().to_string();
            assert!(err.contains("did you mean"), "{err}");
        }
        for source in [
            "self",
            "'self'",
            "'nonce-a'",
            "localhost",
            "*",
            "https://slef",
            "data:",
        ] {
            let policy = ContentSecurityPolicy::new().default_src([source]);
            assert!(policy.check().is_ok(), "{source}");
        }
        let policy = policy().nonce_directives(["script-src"]);
        assert!(policy.check().is_err());
    }

    async fn send(policy: ContentSecurityPolicy) -> (String, String) {
        async fn page(CspNonce(nonce): CspNonce) -> String {
            let mut tera = crate::tera::view_instance();
            tera.add_raw_template("t.html", "{{ csp_nonce() }}|{{ csp_meta_tag() }}")
                .unwrap();
            let shown = tera.render("t.html", &tera::Context::new()).unwrap();
            assert_eq!(
                shown,
                format!(r#"{nonce}|<meta name="csp-nonce" content="{nonce}">"#)
            );
            nonce
        }
        let ctx = tests_cfg::app::get_app_context().await;
        let name = policy.header_name();
        let app = Middleware::new(Some(policy))
            .apply(AXRouter::new().route("/", get(page)))
            .unwrap()
            .with_state(ctx);
        let res = app
            .oneshot(Request::get("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let header = res.headers()[name].to_str().unwrap().to_string();
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (header, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn every_request_has_its_own_nonce() {
        let (header, nonce) = send(policy()).await;
        assert!(header.contains(&format!("'nonce-{nonce}'")), "{header}");
        let (_, other) = send(policy().report_only()).await;
        assert_ne!(nonce, other);
    }

    #[test]
    fn it_is_off_without_a_policy() {
        assert!(!Middleware::new(None).is_enabled());
        assert!(!Middleware::new(Some(ContentSecurityPolicy::new())).is_enabled());
        assert!(Middleware::new(Some(policy())).is_enabled());
    }
}
