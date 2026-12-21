//! Which route a request matched, as Rails' `controller_name`,
//! `action_name` and the route's name.
//!
//! Each route puts one [`RouteInfo`] in the request's extensions before the
//! handler runs. Extractors that load a record read [`RouteInfo::param`] to
//! know which path parameter holds the key; log lines and error pages print
//! it as `controller#action` (`posts#show`); a handler takes it as an
//! argument to branch on the action, as Rails' `action_name`.
//!
//! The value is shared: cloning it bumps one reference count.

use std::{borrow::Cow, fmt, sync::Arc};

use axum::{extract::FromRequestParts, http::request::Parts, routing::MethodRouter, Extension};

use crate::errors::Error;

/// The route a request matched: its name, controller, action and the path
/// parameter that holds the record key.
///
/// | Field        | Example     | Rails                             |
/// |--------------|-------------|-----------------------------------|
/// | `name`       | `api_post`  | the route name (`api_post_path`)  |
/// | `controller` | `api/posts` | `controller_path`                 |
/// | `action`     | `show`      | `action_name`                     |
/// | `param`      | `id`        | `param:` on `resources` (`:id`)   |
///
/// A route drawn without a name (a bare `get`) has `name() == None`.
/// `param` is `"id"` unless the route set another.
#[derive(Clone)]
pub struct RouteInfo {
    inner: Arc<Inner>,
}

struct Inner {
    name: Option<Cow<'static, str>>,
    controller: &'static str,
    action: &'static str,
    param: &'static str,
    defaults: Vec<(&'static str, &'static str)>,
}

impl RouteInfo {
    /// The route info for `controller#action`, keyed by the `id` parameter
    /// and without a name.
    #[must_use]
    pub fn new(controller: &'static str, action: &'static str) -> Self {
        Self {
            inner: Arc::new(Inner {
                name: None,
                controller,
                action,
                param: "id",
                defaults: Vec::new(),
            }),
        }
    }

    /// The same route, named `name` (`"api_post"`).
    #[must_use]
    pub fn with_name(self, name: impl Into<Cow<'static, str>>) -> Self {
        Self {
            inner: Arc::new(Inner {
                name: Some(name.into()),
                controller: self.inner.controller,
                action: self.inner.action,
                param: self.inner.param,
                defaults: self.inner.defaults.clone(),
            }),
        }
    }

    /// The same route, with its record key in the `param` path parameter
    /// (`"slug"`) instead of `id`.
    #[must_use]
    pub fn with_param(self, param: &'static str) -> Self {
        Self {
            inner: Arc::new(Inner {
                name: self.inner.name.clone(),
                controller: self.inner.controller,
                action: self.inner.action,
                param,
                defaults: self.inner.defaults.clone(),
            }),
        }
    }

    /// The same route, with its default parameters (`("format", "json")`):
    /// Rails' `defaults:`.
    #[must_use]
    pub fn with_defaults(self, defaults: Vec<(&'static str, &'static str)>) -> Self {
        Self {
            inner: Arc::new(Inner {
                name: self.inner.name.clone(),
                controller: self.inner.controller,
                action: self.inner.action,
                param: self.inner.param,
                defaults,
            }),
        }
    }

    /// The route's name (`"api_post"`), if it has one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.inner.name.as_deref()
    }

    /// The controller path (`"api/posts"`).
    #[must_use]
    pub fn controller(&self) -> &'static str {
        self.inner.controller
    }

    /// The action (`"show"`).
    #[must_use]
    pub fn action(&self) -> &'static str {
        self.inner.action
    }

    /// The path parameter that holds the record key (`"id"`).
    #[must_use]
    pub fn param(&self) -> &'static str {
        self.inner.param
    }

    /// The value the route's `defaults` give the parameter `name`. The
    /// [`RespondTo`](super::middleware::format::RespondTo) extractor reads
    /// `format` here.
    #[must_use]
    pub fn default_param(&self, name: &str) -> Option<&'static str> {
        self.inner
            .defaults
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
    }

    /// The route info of the request these parts belong to, if its route
    /// put one in.
    #[must_use]
    pub fn of(parts: &Parts) -> Option<&Self> {
        parts.extensions.get::<Self>()
    }
}

impl fmt::Display for RouteInfo {
    /// `controller#action`, as Rails prints it: `api/posts#show`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.inner.controller, self.inner.action)
    }
}

impl fmt::Debug for RouteInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RouteInfo")
            .field("name", &self.inner.name)
            .field("controller", &self.inner.controller)
            .field("action", &self.inner.action)
            .field("param", &self.inner.param)
            .field("defaults", &self.inner.defaults)
            .finish()
    }
}

impl PartialEq for RouteInfo {
    fn eq(&self, other: &Self) -> bool {
        self.inner.name == other.inner.name
            && self.inner.controller == other.inner.controller
            && self.inner.action == other.inner.action
            && self.inner.param == other.inner.param
            && self.inner.defaults == other.inner.defaults
    }
}

impl Eq for RouteInfo {}

/// A handler that takes `info: RouteInfo` gets the matched route's info.
///
/// A route that put none in (one added in `Hooks::after_routes`, outside the
/// route table) is a programming error: the request fails with a 500 and the
/// log says so.
impl<S> FromRequestParts<S> for RouteInfo
where
    S: Send + Sync,
{
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        Self::of(parts).cloned().ok_or_else(|| {
            let message = "this route has no RouteInfo; it was not drawn in the route table";
            tracing::error!("{message}");
            Error::Message(message.to_string())
        })
    }
}

/// Where a route's [`RouteInfo`] enters the request: the route's handler is
/// wrapped so the info is in the extensions before any extractor runs.
///
/// With `None` (a redirect, which runs no action) the handler is returned
/// unchanged.
pub(crate) fn with_route_info<S>(
    method: MethodRouter<S>,
    info: Option<RouteInfo>,
) -> MethodRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    match info {
        Some(info) => method.layer(Extension(info)),
        None => method,
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::Request, routing::get, Router};
    use tower::ServiceExt;

    use super::*;

    #[test]
    fn prints_as_controller_hash_action() {
        let info = RouteInfo::new("api/posts", "show").with_name("api_post");
        assert_eq!(info.to_string(), "api/posts#show");
        assert_eq!(info.name(), Some("api_post"));
        assert_eq!(info.param(), "id");
        assert_eq!(info.clone().with_param("slug").param(), "slug");
    }

    #[tokio::test]
    async fn a_handler_reads_the_info_its_route_put_in() {
        async fn show(info: RouteInfo) -> String {
            info.to_string()
        }
        let info = RouteInfo::new("posts", "show");
        let app: Router =
            Router::new().route("/posts/{id}", with_route_info(get(show), Some(info)));
        let res = app
            .oneshot(Request::get("/posts/7").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(&body[..], b"posts#show");
    }
}
