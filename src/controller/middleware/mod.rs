//! Base Middleware for Loco Application
//!
//! This module defines the various middleware components that Loco provides.
//! Each middleware is responsible for handling different aspects of request
//! processing, such as authentication, logging, CORS, compression, and error
//! handling. The middleware can be easily configured and applied to the
//! application's router.

#[cfg(feature = "auth")]
pub mod auth_session;
pub mod catch_panic;
pub mod compression;
pub mod content_security_policy;
pub mod cors;
pub mod error_pages;
pub mod etag;
pub mod fallback;
#[cfg(feature = "auth")]
pub mod flash;
pub mod forgery_protection;
pub mod format;
pub mod host_authorization;
pub mod limit_payload;
pub mod logger;
pub mod method_override;
pub mod powered_by;
pub mod remote_ip;
pub mod request_id;
pub mod respond_to;
pub mod secure_headers;
pub mod spa;
mod stack;
#[cfg(feature = "embedded-assets")]
pub mod static_assets_embedded;
pub(crate) mod steps;
#[cfg(feature = "embedded-assets")]
pub use static_assets_embedded as static_assets;

#[cfg(not(feature = "embedded-assets"))]
pub mod static_assets;
pub mod timeout;

use axum::Router as AXRouter;
use serde::{Deserialize, Serialize};
pub use stack::MiddlewareStack;

use crate::{app::AppContext, environment::Environment, Result};

/// Trait representing the behavior of middleware components in the application.
/// When implementing a new middleware, make sure to go over this checklist:
/// * The name of the middleware should be an ID that is similar to the field
///   name in configuration (look at how `serde` calls it)
/// * Default value implementation should be paired with `serde` default
///   handlers and default serialization implementation. Which means deriving
///   `Default` will _not_ work. You can use `serde_json` and serialize a new
///   config from an empty value, which will cause `serde` default value
///   handlers to kick in.
/// * If you need completely blank values for configuration (for example for
///   testing), implement an `::empty() -> Self` call ad-hoc.
pub trait MiddlewareLayer {
    /// Returns the name of the middleware.
    /// This should match the name of the property in the containing
    /// `middleware` section in configuration (as named by `serde`)
    fn name(&self) -> &'static str;

    /// Returns whether the middleware is enabled or not.
    /// If the middleware is switchable, take this value from a configuration
    /// value
    fn is_enabled(&self) -> bool {
        true
    }

    /// Returns middleware config.
    ///
    /// # Errors
    /// when could not convert middleware to [`serde_json::Value`]
    fn config(&self) -> serde_json::Result<serde_json::Value>;

    /// The middleware as a step the framework's own list runs, or `None` to
    /// be applied as a layer.
    ///
    /// # Errors
    ///
    /// As [`MiddlewareLayer::apply`].
    #[doc(hidden)]
    fn step(&self) -> Result<Option<Box<dyn steps::Step>>> {
        Ok(None)
    }

    /// [`MiddlewareLayer::step`] of a middleware that has one only around routes
    /// drawn in a [`RouteSet`](crate::controller::RouteSet).
    #[doc(hidden)]
    fn step_around_drawn(&self) -> Option<Box<dyn steps::Step>> {
        None
    }

    /// Whether [`MiddlewareLayer::apply`] only wraps the routes there are, and
    /// adds none that answers a `PATCH`, `PUT` or `DELETE`. `method_override`
    /// routes a request twice around one that might.
    #[doc(hidden)]
    fn adds_no_action(&self) -> bool {
        false
    }

    /// Applies the middleware to the given Axum router and returns the modified
    /// router.
    ///
    /// # Errors
    ///
    /// If there is an issue when adding the middleware to the router.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>>;
}

/// A middleware config with every field at its serde default.
///
/// Decodes an empty YAML mapping, the same path the config file takes, so
/// this reuses that decoding code rather than compiling a second copy for
/// another format.
pub(crate) fn defaults<T: serde::de::DeserializeOwned>() -> T {
    serde_yaml::from_value(serde_yaml::Value::Mapping(serde_yaml::Mapping::new()))
        .expect("every middleware config field has a serde default")
}

/// Axum panics on a path to mount at that does not start with `/`.
fn check_static_uri(uri: &str) -> Result<()> {
    if uri.starts_with('/') {
        return Ok(());
    }
    Err(crate::Error::Message(format!(
        "server.middlewares.static.folder.uri must start with `/`, such as `/static`: it is \
         `{uri}`"
    )))
}

/// The built-in middleware as a [`MiddlewareStack`], outermost first, each
/// layer configured from `config/<env>.yaml`. The app edits it in
/// [`Hooks::middleware`](crate::app::Hooks::middleware).
#[must_use]
pub fn default_stack(ctx: &AppContext) -> MiddlewareStack {
    let middlewares = ctx
        .config
        .server
        .middlewares
        .in_force(&ctx.config, &ctx.environment);

    // Built innermost first with `unshift`: each layer goes outside the ones
    // before it, which is the order of the `Vec` this replaced.
    let mut stack = MiddlewareStack::new();
    stack.unshift(middlewares.limit_payload);
    // Writes server-side session changes before the response is sent; only
    // active with `auth.session.store: database | redis`.
    #[cfg(feature = "auth")]
    stack.unshift(auth_session::AuthSession::new(ctx));
    // Hands the flash cookie to extractors and Tera functions, and removes it
    // once a page could have shown it; active when `auth.session` is set.
    #[cfg(feature = "auth")]
    stack.unshift(flash::FlashMessages::new(ctx));
    stack.unshift(middlewares.cors);
    stack.unshift(middlewares.catch_panic);
    stack.unshift(middlewares.etag);
    stack.unshift(middlewares.remote_ip);
    stack.unshift(middlewares.compression);
    stack.unshift(middlewares.timeout_request);
    stack.unshift(middlewares.static_assets);
    stack.unshift(middlewares.spa);
    // The CSP header with its nonce, `server.csp`. Inside `secure_headers`,
    // whose preset policy yields to it.
    stack.unshift(content_security_policy::Middleware::new(
        ctx.config.server.csp.clone(),
    ));
    stack.unshift(forgery_protection::Middleware::new(
        middlewares.forgery_protection,
        ctx,
    ));
    stack.unshift(logger::new(&middlewares.logger, &ctx.environment));
    stack.unshift(middlewares.request_id);
    // HTML error pages for browsers (`views/errors/<status>.html`), unless
    // `errors.pages: false`. Just inside `fallback`, so an unmatched route
    // still gets the fallback page.
    stack.unshift(error_pages::ErrorPages::new(ctx));
    stack.unshift(middlewares.fallback);
    // Outside `fallback` and `forgery_protection`, so that their answers have the headers too.
    stack.unshift(middlewares.secure_headers);
    // Respond-to middleware: `.json` paths and a JSON prefix. It wraps the
    // finished app, so it must stay after `fallback` and `static`.
    stack.unshift(respond_to::new(&middlewares.respond_to, ctx));
    // `PATCH` and `DELETE` from an HTML form (`_method`). It changes what is
    // routed, so it wraps the finished app too.
    stack.unshift(method_override::MethodOverride::new(
        middlewares.method_override,
        ctx,
    ));
    // Refuses a `Host` the app does not serve, before anything else reads the
    // request; `server.hosts`, on in production.
    stack.unshift(host_authorization::HostAuthorization::new(ctx));
    // Powered by middleware with a default identifier
    stack.unshift(powered_by::new(ctx.config.server.ident.as_deref()));
    stack
}

/// The stack `H` serves: [`default_stack`] edited by
/// [`Hooks::middleware`](crate::app::Hooks::middleware).
///
/// # Errors
/// Every anchor `H::middleware` named that is not in the stack, in one
/// error.
pub fn build_stack<H: crate::app::Hooks>(ctx: &AppContext) -> Result<MiddlewareStack> {
    build_stack_of(crate::app::object::hooks_of::<H>(), ctx)
}

pub(crate) fn build_stack_of(
    hooks: crate::app::object::AnyApp,
    ctx: &AppContext,
) -> Result<MiddlewareStack> {
    let mut stack = default_stack(ctx);
    hooks.middleware(&mut stack);
    stack.check()?;
    Ok(stack)
}

/// Server middleware configuration structure.
#[derive(Default, Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    /// Compression for the response.
    pub compression: Option<compression::Compression>,

    /// Etag cache headers.
    pub etag: Option<etag::Etag>,

    /// Limit the payload request.
    pub limit_payload: Option<limit_payload::LimitPayload>,

    /// Logger and augmenting trace id with request data
    pub logger: Option<logger::Config>,

    /// Catch any code panic and log the error.
    pub catch_panic: Option<catch_panic::CatchPanic>,

    /// Setting a global timeout for requests
    pub timeout_request: Option<timeout::TimeOut>,

    /// CORS configuration
    pub cors: Option<cors::Cors>,

    /// Serving static assets
    #[serde(rename = "static")]
    pub static_assets: Option<static_assets::StaticAssets>,

    /// Serving a single-page app build (for example `frontend/dist`) with an
    /// `index.html` fallback for client-side routes
    pub spa: Option<spa::Spa>,

    /// Sets a set of secure headers
    pub secure_headers: Option<secure_headers::SecureHeader>,

    /// Resolves the client's remote IP from a single, configured, trusted
    /// source (a header such as `X-Forwarded-For`, or the raw socket) when
    /// behind a proxy or load balancer.
    pub remote_ip: Option<remote_ip::RemoteIpMiddleware>,

    /// Configure fallback behavior when hitting a missing URL
    pub fallback: Option<fallback::Fallback>,

    /// Request ID
    pub request_id: Option<request_id::RequestId>,

    /// `PATCH`, `PUT` and `DELETE` from an HTML form's `_method` field
    pub method_override: Option<method_override::Config>,

    /// Answer `.json` paths and a JSON prefix from the same actions.
    pub respond_to: Option<respond_to::Config>,

    /// Refuses cross-site state-changing requests (CSRF), by `Sec-Fetch-Site`
    /// / `Origin` or by authenticity token.
    #[serde(default, deserialize_with = "forgery_protection::written")]
    pub forgery_protection: Option<forgery_protection::ForgeryProtection>,
}

/// [`Config`] with the default of every block that is not written.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct InForce {
    compression: compression::Compression,
    etag: etag::Etag,
    limit_payload: limit_payload::LimitPayload,
    logger: logger::Config,
    catch_panic: catch_panic::CatchPanic,
    timeout_request: timeout::TimeOut,
    cors: cors::Cors,
    #[serde(rename = "static")]
    static_assets: static_assets::StaticAssets,
    spa: spa::Spa,
    secure_headers: secure_headers::SecureHeader,
    remote_ip: remote_ip::RemoteIpMiddleware,
    fallback: fallback::Fallback,
    request_id: request_id::RequestId,
    method_override: method_override::Config,
    respond_to: respond_to::Config,
    forgery_protection: forgery_protection::ForgeryProtection,
}

impl Config {
    /// What each middleware does in an app with `config` in `environment`.
    pub(crate) fn in_force(
        &self,
        config: &crate::config::Config,
        environment: &Environment,
    ) -> InForce {
        let written = self.clone();
        InForce {
            compression: written
                .compression
                .unwrap_or(compression::Compression { enable: false }),
            etag: written.etag.unwrap_or(etag::Etag { enable: true }),
            limit_payload: written.limit_payload.unwrap_or_default(),
            logger: written.logger.unwrap_or(logger::Config { enable: true }),
            catch_panic: written
                .catch_panic
                .unwrap_or(catch_panic::CatchPanic { enable: true }),
            timeout_request: written.timeout_request.unwrap_or_else(|| timeout::TimeOut {
                enable: false,
                ..Default::default()
            }),
            cors: written.cors.unwrap_or_else(|| cors::Cors {
                enable: false,
                ..Default::default()
            }),
            static_assets: written
                .static_assets
                .unwrap_or_else(|| static_assets::StaticAssets {
                    enable: false,
                    ..Default::default()
                }),
            spa: written.spa.unwrap_or_else(|| spa::Spa {
                enable: false,
                ..Default::default()
            }),
            // The headers Rails sends.
            secure_headers: written.secure_headers.unwrap_or_else(|| {
                secure_headers::SecureHeader {
                    preset: "rails".to_string(),
                    ..Default::default()
                }
            }),
            remote_ip: written
                .remote_ip
                .unwrap_or_else(|| remote_ip::RemoteIpMiddleware {
                    enable: false,
                    ..Default::default()
                }),
            fallback: written.fallback.unwrap_or_else(|| fallback::Fallback {
                enable: *environment != Environment::Production,
                ..Default::default()
            }),
            request_id: written
                .request_id
                .unwrap_or(request_id::RequestId { enable: true }),
            method_override: written.method_override.unwrap_or_default(),
            respond_to: written.respond_to.unwrap_or_default(),
            // CSRF: on for an app that signs in with a cookie, as only a cookie is sent along by
            // another site.
            forgery_protection: written.forgery_protection.unwrap_or_else(|| {
                let auth = config.auth.as_ref();
                forgery_protection::ForgeryProtection {
                    enable: auth.is_some_and(|auth| auth.session.is_some()),
                    ..Default::default()
                }
            }),
        }
    }
}

#[cfg(test)]
mod default_stack_tests {
    use super::*;
    use crate::tests_cfg::app::get_app_context;

    /// The order of the default stack, innermost first.
    const ORDER: &[&str] = &[
        "limit_payload",
        "auth_session",
        "flash",
        "cors",
        "catch_panic",
        "etag",
        "remote_ip",
        "compression",
        "timeout_request",
        "static",
        "spa",
        "content_security_policy",
        "forgery_protection",
        "logger",
        "request_id",
        "error_pages",
        "fallback",
        "secure_headers",
        "respond_to",
        "method_override",
        "host_authorization",
        "powered_by",
    ];

    #[tokio::test]
    async fn the_default_stack_keeps_its_order() {
        let ctx = get_app_context().await;
        let innermost_first: Vec<&str> = default_stack(&ctx)
            .into_layers()
            .iter()
            .map(|m| m.name())
            .collect();
        let want: Vec<&str> = ORDER
            .iter()
            .copied()
            .filter(|n| cfg!(feature = "auth") || !matches!(*n, "auth_session" | "flash"))
            .collect();
        assert_eq!(innermost_first, want);
        // and the listing is the reverse: powered_by is outermost.
        assert_eq!(default_stack(&ctx).names().first(), Some(&"powered_by"));
    }

    #[tokio::test]
    async fn default_headers_are_on_in_every_environment() {
        use axum::{body::Body, http::Request, routing::get};
        use tower::ServiceExt;

        async fn headers(ctx: &AppContext) -> axum::http::HeaderMap {
            let layers = default_stack(ctx).into_layers();
            let layer = layers
                .iter()
                .find(|layer| layer.name() == "secure_headers")
                .unwrap();
            let mut app = AXRouter::new().route("/", get(|| async { "ok" }));
            if layer.is_enabled() {
                app = layer.apply(app).unwrap();
            }
            let request = Request::builder().uri("/").body(Body::empty()).unwrap();
            let response = app.with_state(ctx.clone()).oneshot(request).await.unwrap();
            response.headers().clone()
        }

        let mut ctx = get_app_context().await;
        for environment in [
            Environment::Development,
            Environment::Test,
            Environment::Production,
            Environment::Any("staging".to_string()),
        ] {
            ctx.environment = environment;
            let headers = headers(&ctx).await;
            for (name, value) in [
                ("x-frame-options", "SAMEORIGIN"),
                ("x-xss-protection", "0"),
                ("x-content-type-options", "nosniff"),
                ("x-permitted-cross-domain-policies", "none"),
                ("referrer-policy", "strict-origin-when-cross-origin"),
            ] {
                assert_eq!(headers.get(name).unwrap(), value, "{name}");
            }
            // As in Rails, these two are the app's to choose.
            assert!(!headers.contains_key("content-security-policy"));
            assert!(!headers.contains_key("strict-transport-security"));
        }

        // A block that does not say `enable` does not turn them off.
        ctx.config.server.middlewares =
            serde_yaml::from_str("secure_headers: { overrides: { x-frame-options: DENY } }")
                .unwrap();
        let changed = headers(&ctx).await;
        assert_eq!(changed["x-frame-options"], "DENY");
        assert_eq!(changed["x-content-type-options"], "nosniff");

        ctx.config.server.middlewares =
            serde_yaml::from_str("secure_headers: { enable: false }").unwrap();
        assert!(!headers(&ctx).await.contains_key("x-frame-options"));
    }

    #[tokio::test]
    async fn forgery_protection_is_off_only_when_it_is_turned_off() {
        let is_on = |ctx: &AppContext| {
            let layers = default_stack(ctx).into_layers();
            let mut found = layers.iter().filter(|l| l.name() == "forgery_protection");
            found.next().unwrap().is_enabled()
        };
        let mut ctx = get_app_context().await;
        for (block, on) in [
            ("forgery_protection: { exempt: [/api/] }", true),
            ("forgery_protection: {}", true),
            ("forgery_protection:", true),
            ("forgery_protection: { enable: true }", true),
            ("forgery_protection: { enable: false }", false),
        ] {
            ctx.config.server.middlewares = serde_yaml::from_str(block).unwrap();
            assert_eq!(is_on(&ctx), on, "{block}");
        }

        // Without a block, on for an app that signs in with a cookie.
        ctx.config.server.middlewares = Config::default();
        ctx.config.auth = None;
        assert!(!is_on(&ctx));
        ctx.config.auth =
            serde_yaml::from_str("{ session: { secret: 0123456789abcdef } }").unwrap();
        assert!(is_on(&ctx));
    }

    #[tokio::test]
    async fn edits_by_type_apply_and_bad_anchors_are_reported() {
        struct Missing;
        let ctx = get_app_context().await;
        let mut stack = default_stack(&ctx);
        stack.remove::<powered_by::PoweredBy>();
        stack.insert_after::<request_id::RequestId>(request_id::RequestId { enable: true });
        assert!(!stack.names().contains(&"powered_by"));
        stack.check().unwrap();
        stack.insert_before::<Missing>(request_id::RequestId { enable: true });
        let err = stack.check().unwrap_err().to_string();
        assert!(err.contains("insert_before"), "{err}");
    }
}
