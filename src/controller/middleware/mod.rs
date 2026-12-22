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

/// The layers [`Hooks::middlewares`](crate::app::Hooks::middlewares) applies
/// by default, innermost first, as the router takes them: [`default_stack`]
/// without the types.
#[must_use]
pub fn default_middleware_stack(ctx: &AppContext) -> Vec<Box<dyn MiddlewareLayer>> {
    default_stack(ctx).into_layers()
}

/// The built-in middleware as a [`MiddlewareStack`], outermost first, each
/// layer configured from `config/<env>.yaml`. The app edits it in
/// [`Hooks::middleware`](crate::app::Hooks::middleware).
#[allow(clippy::unnecessary_lazy_evaluations)]
// One flat list, a layer per entry: splitting it would hide the order.
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn default_stack(ctx: &AppContext) -> MiddlewareStack {
    // Shortened reference to middlewares
    let middlewares = &ctx.config.server.middlewares;

    // Built innermost first with `unshift`: each layer goes outside the ones
    // before it, which is the order of the `Vec` this replaced.
    let mut stack = MiddlewareStack::new();
    // Limit Payload middleware with a default if none
    stack.unshift(middlewares.limit_payload.clone().unwrap_or_default());
    // Writes server-side session changes before the response is sent; only
    // active with `auth.session.store: database | redis`.
    #[cfg(feature = "auth")]
    stack.unshift(auth_session::AuthSession::new(ctx));
    // Hands the flash cookie to extractors and Tera functions, and removes it
    // once a page could have shown it; active when `auth.session` is set.
    #[cfg(feature = "auth")]
    stack.unshift(flash::FlashMessages::new(ctx));
    // CORS middleware with a default if none
    stack.unshift(middlewares.cors.clone().unwrap_or_else(|| cors::Cors {
        enable: false,
        ..Default::default()
    }));
    // Catch Panic middleware with a default if none
    stack.unshift(
        middlewares
            .catch_panic
            .clone()
            .unwrap_or_else(|| catch_panic::CatchPanic { enable: true }),
    );
    // Etag middleware with a default if none
    stack.unshift(
        middlewares
            .etag
            .clone()
            .unwrap_or_else(|| etag::Etag { enable: true }),
    );
    // Remote IP middleware with a default if none
    stack.unshift(
        middlewares
            .remote_ip
            .clone()
            .unwrap_or_else(|| remote_ip::RemoteIpMiddleware {
                enable: false,
                ..Default::default()
            }),
    );
    // Compression middleware with a default if none
    stack.unshift(
        middlewares
            .compression
            .clone()
            .unwrap_or_else(|| compression::Compression { enable: false }),
    );
    // Timeout Request middleware with a default if none
    stack.unshift(
        middlewares
            .timeout_request
            .clone()
            .unwrap_or_else(|| timeout::TimeOut {
                enable: false,
                ..Default::default()
            }),
    );
    // Static Assets middleware with a default if none
    stack.unshift(middlewares.static_assets.clone().unwrap_or_else(|| {
        static_assets::StaticAssets {
            enable: false,
            ..Default::default()
        }
    }));
    // SPA middleware with a default if none
    stack.unshift(middlewares.spa.clone().unwrap_or_else(|| spa::Spa {
        enable: false,
        ..Default::default()
    }));
    // The CSP header with its nonce, `server.csp`. Inside `secure_headers`,
    // whose preset policy yields to it.
    stack.unshift(content_security_policy::Middleware::new(
        ctx.config.server.csp.clone(),
    ));
    // Secure Headers middleware with a default if none
    stack.unshift(middlewares.secure_headers.clone().unwrap_or_else(|| {
        secure_headers::SecureHeader {
            enable: false,
            ..Default::default()
        }
    }));
    // Forgery protection (CSRF), off unless configured
    stack.unshift(forgery_protection::Middleware::new(
        middlewares.forgery_protection.clone().unwrap_or_default(),
        ctx,
    ));
    // Logger middleware with default logger configuration
    stack.unshift(logger::new(
        &middlewares
            .logger
            .clone()
            .unwrap_or_else(|| logger::Config { enable: true }),
        &ctx.environment,
    ));
    // Request ID middleware with a default if none
    stack.unshift(
        middlewares
            .request_id
            .clone()
            .unwrap_or_else(|| request_id::RequestId { enable: true }),
    );
    // HTML error pages for browsers (`views/errors/<status>.html`), unless
    // `errors.pages: false`. Just inside `fallback`, so an unmatched route
    // still gets the fallback page.
    stack.unshift(error_pages::ErrorPages::new(ctx));
    // Fallback middleware with a default if none
    stack.unshift(
        middlewares
            .fallback
            .clone()
            .unwrap_or_else(|| fallback::Fallback {
                enable: ctx.environment != Environment::Production,
                ..Default::default()
            }),
    );
    // Respond-to middleware: `.json` paths and a JSON prefix. It wraps the
    // finished app, so it must stay after `fallback` and `static`.
    stack.unshift(respond_to::new(
        &middlewares.respond_to.clone().unwrap_or_default(),
        ctx,
    ));
    // `PATCH` and `DELETE` from an HTML form (`_method`). It changes what is
    // routed, so it wraps the finished app too.
    stack.unshift(method_override::MethodOverride::new(
        middlewares.method_override.clone().unwrap_or_default(),
        ctx,
    ));
    // Refuses a `Host` the app does not serve, before anything else reads the
    // request; `server.hosts`, on in production.
    stack.unshift(host_authorization::HostAuthorization::new(ctx));
    // Powered by middleware with a default identifier
    stack.unshift(powered_by::new(ctx.config.server.ident.as_deref()));
    stack
}

/// What the default [`Hooks::middlewares`](crate::app::Hooks::middlewares)
/// leaves in the context's shared store when `Hooks::middleware` named an
/// anchor that is not in the stack; read by [`take_stack_error`].
struct StackError(String);

pub(crate) fn record_stack_error(ctx: &AppContext, stack: &MiddlewareStack) {
    if let Err(err) = stack.check() {
        ctx.shared_store.insert(StackError(err.to_string()));
    }
}

/// Turns what the last [`Hooks::middlewares`](crate::app::Hooks::middlewares)
/// call recorded into an error.
///
/// # Errors
/// Every missing anchor, in one error.
pub fn take_stack_error(ctx: &AppContext) -> Result<()> {
    match ctx.shared_store.remove::<StackError>() {
        Some(StackError(message)) => Err(crate::Error::Message(message)),
        None => Ok(()),
    }
}

/// The layers `H` serves, innermost first (as the router takes them), or the
/// stack's errors.
///
/// # Errors
/// Every anchor `Hooks::middleware` named that is not in the stack.
pub fn layers_of<H: crate::app::Hooks>(ctx: &AppContext) -> Result<Vec<Box<dyn MiddlewareLayer>>> {
    let layers = H::middlewares(ctx);
    take_stack_error(ctx)?;
    Ok(layers)
}

/// The stack `H` serves: [`default_stack`] edited by
/// [`Hooks::middleware`](crate::app::Hooks::middleware).
///
/// # Errors
/// Every anchor `H::middleware` named that is not in the stack, in one
/// error.
pub fn build_stack<H: crate::app::Hooks>(ctx: &AppContext) -> Result<MiddlewareStack> {
    let mut stack = default_stack(ctx);
    H::middleware(&mut stack);
    stack.check()?;
    Ok(stack)
}

/// Ergonomic, Rails-style edits to a middleware stack.
///
/// Operates on a `Vec<Box<dyn MiddlewareLayer>>`, for use inside
/// [`crate::app::Hooks::middlewares`] when you want to tweak the default stack
/// (from [`default_middleware_stack`]) rather than rebuild it.
///
/// Middlewares are matched by [`MiddlewareLayer::name`]. Positions are relative
/// to the stack `Vec`. Note the application order: the stack is applied in `Vec`
/// order and each middleware wraps the router, so a middleware **later** in the
/// `Vec` runs **earlier** in request processing (tower is LIFO).
///
/// If no middleware matches `name`, the operation logs a warning; `insert_before`
/// / `insert_after` still append the new middleware (so it is not silently
/// dropped), while `replace` / `delete` leave the stack unchanged.
pub trait MiddlewareStackExt {
    /// Insert `middleware` immediately before the first middleware named `name`.
    fn insert_before(&mut self, name: &str, middleware: Box<dyn MiddlewareLayer>) -> &mut Self;
    /// Insert `middleware` immediately after the first middleware named `name`.
    fn insert_after(&mut self, name: &str, middleware: Box<dyn MiddlewareLayer>) -> &mut Self;
    /// Replace the first middleware named `name` with `middleware`.
    fn replace(&mut self, name: &str, middleware: Box<dyn MiddlewareLayer>) -> &mut Self;
    /// Remove the first middleware named `name`.
    fn delete(&mut self, name: &str) -> &mut Self;
}

impl MiddlewareStackExt for Vec<Box<dyn MiddlewareLayer>> {
    fn insert_before(&mut self, name: &str, middleware: Box<dyn MiddlewareLayer>) -> &mut Self {
        if let Some(idx) = self.iter().position(|m| m.name() == name) {
            self.insert(idx, middleware);
        } else {
            tracing::warn!(
                middleware = name,
                "insert_before: no middleware named `{name}` in the stack; appending instead"
            );
            self.push(middleware);
        }
        self
    }

    fn insert_after(&mut self, name: &str, middleware: Box<dyn MiddlewareLayer>) -> &mut Self {
        if let Some(idx) = self.iter().position(|m| m.name() == name) {
            self.insert(idx + 1, middleware);
        } else {
            tracing::warn!(
                middleware = name,
                "insert_after: no middleware named `{name}` in the stack; appending instead"
            );
            self.push(middleware);
        }
        self
    }

    fn replace(&mut self, name: &str, middleware: Box<dyn MiddlewareLayer>) -> &mut Self {
        if let Some(idx) = self.iter().position(|m| m.name() == name) {
            self[idx] = middleware;
        } else {
            tracing::warn!(
                middleware = name,
                "replace: no middleware named `{name}` in the stack; leaving stack unchanged"
            );
        }
        self
    }

    fn delete(&mut self, name: &str) -> &mut Self {
        if let Some(idx) = self.iter().position(|m| m.name() == name) {
            self.remove(idx);
        } else {
            tracing::warn!(
                middleware = name,
                "delete: no middleware named `{name}` in the stack; leaving stack unchanged"
            );
        }
        self
    }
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
    pub forgery_protection: Option<forgery_protection::ForgeryProtection>,
}

#[cfg(test)]
mod stack_ext_tests {
    use super::{MiddlewareLayer, MiddlewareStackExt};

    struct DummyMw(&'static str);
    impl MiddlewareLayer for DummyMw {
        fn name(&self) -> &'static str {
            self.0
        }
        fn config(&self) -> serde_json::Result<serde_json::Value> {
            Ok(serde_json::Value::Null)
        }
        fn apply(
            &self,
            app: axum::Router<crate::app::AppContext>,
        ) -> crate::Result<axum::Router<crate::app::AppContext>> {
            Ok(app)
        }
    }

    fn stack(names: &[&'static str]) -> Vec<Box<dyn MiddlewareLayer>> {
        names
            .iter()
            .map(|n| Box::new(DummyMw(n)) as Box<dyn MiddlewareLayer>)
            .collect()
    }

    fn names(stack: &[Box<dyn MiddlewareLayer>]) -> Vec<&'static str> {
        stack.iter().map(|m| m.name()).collect()
    }

    #[test]
    fn insert_before_hit() {
        let mut s = stack(&["a", "b", "c"]);
        s.insert_before("b", Box::new(DummyMw("x")));
        assert_eq!(names(&s), vec!["a", "x", "b", "c"]);
    }

    #[test]
    fn insert_after_hit() {
        let mut s = stack(&["a", "b", "c"]);
        s.insert_after("b", Box::new(DummyMw("x")));
        assert_eq!(names(&s), vec!["a", "b", "x", "c"]);
    }

    #[test]
    fn insert_before_miss_appends() {
        let mut s = stack(&["a", "b", "c"]);
        s.insert_before("nope", Box::new(DummyMw("x")));
        assert_eq!(names(&s), vec!["a", "b", "c", "x"]);
    }

    #[test]
    fn insert_after_miss_appends() {
        let mut s = stack(&["a", "b", "c"]);
        s.insert_after("nope", Box::new(DummyMw("x")));
        assert_eq!(names(&s), vec!["a", "b", "c", "x"]);
    }

    #[test]
    fn replace_hit() {
        let mut s = stack(&["a", "b", "c"]);
        s.replace("b", Box::new(DummyMw("x")));
        assert_eq!(names(&s), vec!["a", "x", "c"]);
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn replace_miss_no_op() {
        let mut s = stack(&["a", "b", "c"]);
        s.replace("nope", Box::new(DummyMw("x")));
        assert_eq!(names(&s), vec!["a", "b", "c"]);
    }

    #[test]
    fn delete_hit() {
        let mut s = stack(&["a", "b", "c"]);
        s.delete("b");
        assert_eq!(names(&s), vec!["a", "c"]);
        assert_eq!(s.len(), 2);
    }

    #[test]
    fn delete_miss_no_op() {
        let mut s = stack(&["a", "b", "c"]);
        s.delete("nope");
        assert_eq!(names(&s), vec!["a", "b", "c"]);
        assert_eq!(s.len(), 3);
    }

    #[test]
    fn chaining_returns_mut_self() {
        let mut s = stack(&["a", "b", "c"]);
        s.insert_before("a", Box::new(DummyMw("x")))
            .insert_after("c", Box::new(DummyMw("y")))
            .replace("b", Box::new(DummyMw("z")))
            .delete("a");
        assert_eq!(names(&s), vec!["x", "z", "c", "y"]);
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
        "secure_headers",
        "forgery_protection",
        "logger",
        "request_id",
        "error_pages",
        "fallback",
        "respond_to",
        "method_override",
        "host_authorization",
        "powered_by",
    ];

    #[tokio::test]
    async fn the_default_stack_keeps_its_order() {
        let ctx = get_app_context().await;
        let innermost_first: Vec<&str> = default_middleware_stack(&ctx)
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
    async fn edits_by_type_apply_and_bad_anchors_are_reported() {
        struct Missing;
        let ctx = get_app_context().await;
        let mut stack = default_stack(&ctx);
        stack.remove::<powered_by::PoweredBy>();
        stack.insert_after::<request_id::RequestId>(request_id::RequestId { enable: true });
        assert!(!stack.names().contains(&"powered_by"));
        stack.check().unwrap();
        stack.insert_before::<Missing>(request_id::RequestId { enable: true });
        record_stack_error(&ctx, &stack);
        let err = take_stack_error(&ctx).unwrap_err().to_string();
        assert!(err.contains("insert_before"), "{err}");
        take_stack_error(&ctx).unwrap();
    }
}
