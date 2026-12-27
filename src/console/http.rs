//! `app` in the console: requests to the app without a server (Rails'
//! `app.get`).

use std::{cell::RefCell, collections::BTreeMap, net::SocketAddr, rc::Rc};

use axum::{
    body::Body,
    extract::ConnectInfo,
    http::{header, HeaderMap, Method, Request},
    Router,
};
use loco_orm::console::{
    self,
    rhai::{Dynamic, Engine, Map},
    ScriptResult,
};
use tower::ServiceExt;

use super::contain::Refusals;
use crate::{
    app::{object::AnyApp, AppContext},
    boot::{run_app_of, StartMode},
    controller::middleware::host_authorization::an_allowed_host,
};

/// The largest body a response may have.
const MAX_BODY: usize = 64 * 1024 * 1024;

type BuildRouter = dyn Fn() -> ScriptResult<Router>;

/// The app, with the cookies its responses set (Rails' integration session).
#[derive(Clone)]
pub(super) struct App {
    build: Rc<BuildRouter>,
    /// What requests ask for, unless they say: the app refuses a host it does not know.
    host: Rc<str>,
    /// Built by the first request: it runs `before_run` and the initializers.
    router: Rc<RefCell<Option<Router>>>,
    cookies: Rc<RefCell<BTreeMap<String, String>>>,
    /// The `Host` of a request that names none.
    host: Rc<str>,
    /// Set in a session that sends no request which may change something.
    refusals: Option<Refusals>,
}

impl App {
    pub(super) fn new(hooks: AnyApp, ctx: AppContext, refusals: Option<Refusals>) -> Self {
        Self {
            host: an_allowed_host(&ctx).into(),
            build: Rc::new(move || {
                let boot = console::wait(run_app_of(hooks, &StartMode::ServerOnly, ctx.clone()))?;
                boot.router
                    .ok_or_else(|| console::error("the app has no router"))
            }),
            router: Rc::default(),
            cookies: Rc::default(),
            refusals,
        }
    }

    fn router(&self) -> ScriptResult<Router> {
        if let Some(router) = self.router.borrow().as_ref() {
            return Ok(router.clone());
        }
        let router = (self.build)()?;
        *self.router.borrow_mut() = Some(router.clone());
        Ok(router)
    }

    fn request(
        &self,
        method: Method,
        path: &str,
        body: &Dynamic,
        headers: &Map,
    ) -> ScriptResult<Response> {
        // The handler of any other method is expected to change something, and
        // not only in the database.
        if let Some(refusals) = &self.refusals
            && !matches!(method, Method::GET | Method::HEAD | Method::OPTIONS)
        {
            return Ok(Response {
                status: 403,
                headers: Rc::default(),
                body: refusals.refuse(&format!("{method} {path}")).into(),
            });
        }
        let mut request = Request::builder().method(method).uri(path);
        if !headers.contains_key("host") {
            request = request.header(header::HOST, &*self.host);
        }
        let cookies = self
            .cookies
            .borrow()
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        if !cookies.is_empty() {
            request = request.header(header::COOKIE, cookies);
        }
        for (name, value) in headers {
            request = request.header(name.as_str(), value.to_string());
        }
        let body = if body.is_unit() {
            Body::empty()
        } else if let Ok(text) = body.clone().into_string() {
            Body::from(text)
        } else {
            request = request.header(header::CONTENT_TYPE, "application/json");
            let json: serde_json::Value =
                console::rhai::serde::from_dynamic(body).map_err(console::error)?;
            Body::from(json.to_string())
        };
        let mut request = request.body(body).map_err(console::error)?;
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 0))));

        let router = self.router()?;
        let response = console::wait(async move {
            let response = match router.oneshot(request).await {
                Ok(response) => response,
                Err(never) => match never {},
            };
            let (parts, body) = response.into_parts();
            axum::body::to_bytes(body, MAX_BODY)
                .await
                .map(|body| Response {
                    status: parts.status.as_u16(),
                    headers: Rc::new(parts.headers),
                    body: String::from_utf8_lossy(&body).into(),
                })
        })?;
        self.keep_cookies(&response.headers);
        Ok(response)
    }

    fn keep_cookies(&self, headers: &HeaderMap) {
        let mut cookies = self.cookies.borrow_mut();
        for set in headers.get_all(header::SET_COOKIE) {
            let Ok(set) = set.to_str() else { continue };
            let mut parts = set.split(';').map(str::trim);
            let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
                continue;
            };
            let expired = parts.any(|p| p.eq_ignore_ascii_case("max-age=0"));
            if expired || value.is_empty() {
                cookies.remove(name);
            } else {
                cookies.insert(name.to_string(), value.to_string());
            }
        }
    }
}

/// A response: `.status`, `.headers`, `.body`, `.json()`.
#[derive(Clone)]
struct Response {
    status: u16,
    headers: Rc<HeaderMap>,
    body: Rc<str>,
}

impl Response {
    fn headers(&self) -> Map {
        self.headers
            .iter()
            .map(|(name, value)| {
                let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
                (name.as_str().into(), value.into())
            })
            .collect()
    }

    fn json(&self) -> ScriptResult<Dynamic> {
        let json: serde_json::Value = serde_json::from_str(&self.body)
            .map_err(|e| console::error(format!("the body is not JSON: {e}")))?;
        console::rhai::serde::to_dynamic(json)
    }

    fn to_map(&self) -> Map {
        let mut map = Map::new();
        map.insert("status".into(), i64::from(self.status).into());
        map.insert("headers".into(), self.headers().into());
        let body = self.json().unwrap_or_else(|_| self.body.to_string().into());
        map.insert("body".into(), body);
        map
    }
}

pub(super) fn register(engine: &mut Engine) {
    engine
        .register_type_with_name::<App>("App")
        .register_fn("inspect", |_: &mut App| "#<App>".to_string())
        .register_fn("to_json", |_: &mut App| "#<App>".to_string())
        .register_type_with_name::<Response>("Response")
        .register_get("status", |r: &mut Response| i64::from(r.status))
        .register_get("body", |r: &mut Response| r.body.to_string())
        .register_get("headers", |r: &mut Response| r.headers())
        .register_fn("json", |r: &mut Response| r.json())
        .register_fn("to_json", |r: &mut Response| r.to_map())
        .register_fn("inspect", |r: &mut Response| {
            format!("#<Response {}> {}", r.status, r.body)
        });

    // `app.get(path)`, `app.get(path, headers)`.
    for (name, method) in [
        ("get", Method::GET),
        ("head", Method::HEAD),
        ("options", Method::OPTIONS),
    ] {
        let bare = method.clone();
        engine
            .register_fn(name, move |app: &mut App, path: &str| {
                app.request(bare.clone(), path, &Dynamic::UNIT, &Map::new())
            })
            .register_fn(name, move |app: &mut App, path: &str, headers: Map| {
                app.request(method.clone(), path, &Dynamic::UNIT, &headers)
            });
    }
    // `app.post(path)`, `app.post(path, body)`, `app.post(path, body, headers)`.
    for (name, method) in [
        ("post", Method::POST),
        ("put", Method::PUT),
        ("patch", Method::PATCH),
        ("delete", Method::DELETE),
    ] {
        let (bare, with_body) = (method.clone(), method.clone());
        engine
            .register_fn(name, move |app: &mut App, path: &str| {
                app.request(bare.clone(), path, &Dynamic::UNIT, &Map::new())
            })
            .register_fn(name, move |app: &mut App, path: &str, body: Dynamic| {
                app.request(with_body.clone(), path, &body, &Map::new())
            })
            .register_fn(
                name,
                move |app: &mut App, path: &str, body: Dynamic, headers: Map| {
                    app.request(method.clone(), path, &body, &headers)
                },
            );
    }
}
