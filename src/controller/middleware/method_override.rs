//! `PATCH`, `PUT` and `DELETE` from an HTML form, which can only `POST`:
//! Rails' `Rack::MethodOverride`.
//!
//! ```html
//! <form action="/session" method="post">
//!   <input type="hidden" name="_method" value="delete">
//! ```
//!
//! A `POST` of a form whose `_method` field is `patch`, `put` or `delete` is
//! routed as that method. Only URL-encoded forms up to 1 MB are looked at. On
//! unless `server.middlewares.method_override.enable` is `false`.

use std::convert::Infallible;

use axum::{
    body::{Body, HttpBody},
    extract::Request,
    http::{header, Method, StatusCode},
    response::{IntoResponse, Response},
    Router as AXRouter,
};
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use tower::ServiceExt;

use crate::{
    app::AppContext,
    controller::middleware::{
        steps::{Enter, Next, Step},
        MiddlewareLayer,
    },
    Result,
};

/// The form field that names the method.
const FIELD: &str = "_method";

/// A larger form is routed as it came, so it is never held in memory here.
const MAX_FORM: usize = 1024 * 1024;

/// `server.middlewares.method_override`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Config {
    #[serde(default = "enabled")]
    pub enable: bool,
}

const fn enabled() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        super::defaults()
    }
}

/// The `method_override` middleware.
#[derive(Clone, Serialize)]
pub struct MethodOverride {
    #[serde(flatten)]
    config: Config,
    #[serde(skip)]
    ctx: AppContext,
}

impl MethodOverride {
    /// Follows `config`.
    #[must_use]
    pub fn new(config: Config, ctx: &AppContext) -> Self {
        Self {
            config,
            ctx: ctx.clone(),
        }
    }
}

impl MiddlewareLayer for MethodOverride {
    fn name(&self) -> &'static str {
        "method_override"
    }

    fn is_enabled(&self) -> bool {
        self.config.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn step_around_drawn(&self) -> Option<Box<dyn Step>> {
        Some(Box::new(ByForm))
    }

    /// Wraps the finished app: the method has to change before it is routed.
    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        let inner = app.with_state(self.ctx.clone());
        Ok(
            AXRouter::new().fallback_service(tower::service_fn(move |req: Request| {
                let inner = inner.clone();
                async move {
                    Ok::<_, Infallible>(match overridden(req).await {
                        Ok(req) => inner.oneshot(req).await.into_response(),
                        Err(refused) => refused,
                    })
                }
            })),
        )
    }
}

/// Changes the method of a request that is routed already. The route it took
/// as a `POST` finds the handler of the new method by [`Overridden`].
struct ByForm;

/// Marks a request whose method is no longer the one it was routed by.
#[derive(Clone, Copy)]
pub struct Overridden;

impl Step for ByForm {
    fn enter(&self, req: &mut Request) -> Enter {
        if may_override(req) {
            Enter::Around
        } else {
            Enter::Pass
        }
    }

    fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        Box::pin(async move {
            match overridden(req).await {
                Ok(mut req) => {
                    if req.method() != Method::POST {
                        req.extensions_mut().insert(Overridden);
                    }
                    next.run(req).await
                }
                Err(refused) => refused,
            }
        })
    }
}

fn may_override(req: &Request) -> bool {
    req.method() == Method::POST && is_small_form(req)
}

/// Whether this is a URL-encoded form no larger than [`MAX_FORM`]. One that
/// does not say how large it is (a chunked body) is not.
fn is_small_form(req: &Request) -> bool {
    let form = req
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|kind| kind.split(';').next())
        .is_some_and(|kind| {
            kind.trim()
                .eq_ignore_ascii_case("application/x-www-form-urlencoded")
        });
    form && req
        .body()
        .size_hint()
        .upper()
        .is_some_and(|len| len <= MAX_FORM as u64)
}

async fn overridden(req: Request) -> std::result::Result<Request, Response> {
    if !may_override(&req) {
        return Ok(req);
    }
    let (mut parts, body) = req.into_parts();
    let bytes = axum::body::to_bytes(body, MAX_FORM)
        .await
        .map_err(|_| StatusCode::BAD_REQUEST.into_response())?;
    let method = url::form_urlencoded::parse(&bytes)
        .find(|(name, _)| name == FIELD)
        .and_then(|(_, value)| match value.to_ascii_lowercase().as_str() {
            "patch" => Some(Method::PATCH),
            "put" => Some(Method::PUT),
            "delete" => Some(Method::DELETE),
            _ => None,
        });
    if let Some(method) = method {
        parts.method = method;
    }
    Ok(Request::from_parts(parts, Body::from(bytes)))
}

#[cfg(test)]
mod tests {
    use axum::routing::{delete, post};

    use super::*;
    use crate::tests_cfg;

    async fn send(content_type: &str, body: &str) -> (StatusCode, String) {
        let ctx = tests_cfg::app::get_app_context().await;
        let routes = delete(|body: String| async move { format!("deleted {body}") })
            .merge(post(|body: String| async move { format!("posted {body}") }));
        let app = MethodOverride::new(Config::default(), &ctx)
            .apply(AXRouter::new().route("/", routes))
            .unwrap()
            .with_state(ctx);
        let req = Request::post("/")
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(body.to_string()))
            .unwrap();
        let res = app.oneshot(req).await.unwrap();
        let status = res.status();
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn a_form_names_its_method() {
        let form = "application/x-www-form-urlencoded; charset=utf-8";
        for (kind, body, want) in [
            (form, "a=1&_method=DELETE", "deleted a=1&_method=DELETE"),
            (form, "a=1", "posted a=1"),
            (form, "_method=get", "posted _method=get"),
            (form, "_method=connect", "posted _method=connect"),
            ("text/plain", "_method=delete", "posted _method=delete"),
        ] {
            assert_eq!(send(kind, body).await, (StatusCode::OK, want.to_string()));
        }
        assert_eq!(
            send(form, "_method=patch").await.0,
            StatusCode::METHOD_NOT_ALLOWED
        );
    }
}
