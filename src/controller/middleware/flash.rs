//! Flash messages, for the redirect after a form post.
//!
//! [`Session::flash`](crate::auth::session::Session::flash),
//! `flash_errors` and `flash_input` write a small signed cookie
//! (`<session cookie name>_flash`, also encrypted with the
//! `auth` feature). This middleware reads it on the next
//! request, so handlers get it through the
//! [`Flash`](crate::auth::session::Flash) extractor and templates through
//! the `flash()`, `old()` and `field_errors()` Tera functions, then removes
//! it once a page has had the chance to show it.
//!
//! A flash is consumed by the first response that is not a redirect and is
//! `text/html`, or an [Inertia](crate::controller::inertia) page. It therefore survives a redirect chain, and a JSON, image or
//! asset request that happens in between, and is shown exactly once (Phoenix's
//! rule; Rails' "the very next request" loses flashes to a favicon hit).
//! `HEAD` requests and prefetches (`Sec-Purpose: prefetch` and its
//! `Purpose` / `X-Purpose` / `X-Sec-Purpose` / `X-Moz` forms, which Turbo
//! and browsers send for hover and speculative loads) never consume it.
//!
//! A page that shows a flash and flashes something new in the same response
//! carries only the new messages on; the ones it showed are not shown again.
//!
//! Part of [`default_stack`](super::default_stack);
//! active when `auth.session` is configured and does nothing for a request
//! without a flash cookie. The extractor and the Tera functions see nothing
//! when [`Hooks::middleware`](crate::app::Hooks::middleware) removes it.

use std::sync::Arc;

use axum::{
    extract::Request,
    http::{header, HeaderMap, HeaderValue, Method},
    response::{IntoResponse, Response},
    Router as AXRouter,
};
use futures_util::future::BoxFuture;
use serde::Serialize;

use crate::{
    app::AppContext,
    auth::{
        cookies::{self, CookieOptions, Key, SignedCookies},
        session::{
            add_flash_cookie, decode_flash, flash_cookie_name, FlashData, FreshFlash, Session,
        },
    },
    controller::{
        inertia::X_INERTIA,
        middleware::{
            steps::{self, Enter, Next, Step},
            MiddlewareLayer,
        },
    },
    Result,
};

tokio::task_local! {
    /// Set only in a request that holds a flash.
    static CURRENT: Arc<FlashData>;
}

/// The `flash` middleware.
#[derive(Debug, Clone, Serialize)]
pub struct FlashMessages {
    /// Whether `auth.session` is configured (and its key available).
    pub enable: bool,
    cookie: String,
    #[serde(skip)]
    key: Option<Key>,
    #[serde(skip)]
    options: CookieOptions,
}

impl FlashMessages {
    /// Enabled when `auth.session` is configured.
    #[must_use]
    pub fn new(ctx: &AppContext) -> Self {
        let configured = ctx
            .config
            .auth
            .as_ref()
            .is_some_and(|auth| auth.session.is_some());
        let key = if configured {
            match cookies::key(ctx) {
                Ok(key) => Some(key),
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "flash messages are disabled: the cookie key is unavailable"
                    );
                    None
                }
            }
        } else {
            None
        };
        Self {
            enable: key.is_some(),
            cookie: flash_cookie_name(&Session::cookie_name(ctx)),
            key,
            options: CookieOptions::from_config(&ctx.config, &ctx.environment),
        }
    }
}

impl MiddlewareLayer for FlashMessages {
    fn name(&self) -> &'static str {
        "flash"
    }

    fn is_enabled(&self) -> bool {
        self.enable
    }

    fn config(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }

    fn step(&self) -> Result<Option<Box<dyn Step>>> {
        Ok(self.key.clone().map(|key| {
            Box::new(HandFlash {
                cookie: self.cookie.clone(),
                key,
                options: self.options.clone(),
            }) as Box<dyn Step>
        }))
    }

    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        steps::apply(self, app)
    }
}

struct HandFlash {
    cookie: String,
    key: Key,
    options: CookieOptions,
}

impl Step for HandFlash {
    fn enter(&self, req: &mut Request) -> Enter {
        if cookies::may_hold(req.headers(), &self.cookie) {
            Enter::Around
        } else {
            Enter::Pass
        }
    }

    fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        Box::pin(run(&self.cookie, &self.key, &self.options, req, next))
    }
}

/// Whether the `Set-Cookie` value `value` is for the cookie `name`.
fn is_for(value: &HeaderValue, name: &str) -> bool {
    value
        .to_str()
        .ok()
        .and_then(|v| v.split_once('='))
        .is_some_and(|(n, _)| n.trim() == name)
}

/// Whether `res` writes or removes the cookie `name`.
fn touches_cookie(res: &Response, name: &str) -> bool {
    res.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .any(|v| is_for(v, name))
}

/// Whether the request is a prefetch, which may never be shown.
fn is_prefetch(headers: &HeaderMap) -> bool {
    [
        "sec-purpose",
        "purpose",
        "x-purpose",
        "x-sec-purpose",
        "x-moz",
    ]
    .iter()
    .any(|name| {
        headers
            .get(*name)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().contains("prefetch"))
    })
}

/// Replaces whatever `res` sets for the cookie `name` with a flash carrying
/// only `fresh`, or with a removal when there is nothing fresh.
fn replace_flash(
    res: &mut Response,
    name: &str,
    fresh: &FlashData,
    key: &Key,
    options: &CookieOptions,
) {
    let kept: Vec<HeaderValue> = res
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter(|v| !is_for(v, name))
        .cloned()
        .collect();
    let headers = res.headers_mut();
    headers.remove(header::SET_COOKIE);
    for value in kept {
        headers.append(header::SET_COOKIE, value);
    }
    let written = if fresh.is_empty() {
        None
    } else {
        let jar = SignedCookies::from_headers(&HeaderMap::new(), key.clone(), options.clone());
        match add_flash_cookie(jar, fresh, name) {
            Ok(jar) => (jar, ())
                .into_response()
                .headers()
                .get(header::SET_COOKIE)
                .cloned(),
            Err(err) => {
                tracing::warn!(error = %err, "could not write the flash cookie");
                None
            }
        }
    };
    let value = written.or_else(|| HeaderValue::from_str(&options.removal(name).to_string()).ok());
    if let Some(value) = value {
        headers.append(header::SET_COOKIE, value);
    }
}

/// Whether `res` is a page that could have shown the flash: HTML, or the JSON
/// of a page for the Inertia client.
fn is_page(res: &Response) -> bool {
    let is_html = || {
        res.headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.trim_start().to_ascii_lowercase().starts_with("text/html"))
    };
    !res.status().is_redirection() && (res.headers().contains_key(X_INERTIA) || is_html())
}

/// The flash in the request's cookie, empty when the cookie is ours but too
/// old. `None` without such a cookie, which is most requests.
fn held_flash(
    headers: &HeaderMap,
    cookie: &str,
    key: &Key,
    options: &CookieOptions,
) -> Option<Arc<FlashData>> {
    if !cookies::may_hold(headers, cookie) {
        return None;
    }
    let jar = SignedCookies::from_headers(headers, key.clone(), options.clone());
    let held = jar.get(cookie)?;
    Some(Arc::new(
        decode_flash(held.value(), key, cookie).unwrap_or_default(),
    ))
}

async fn run(
    cookie: &str,
    key: &Key,
    options: &CookieOptions,
    mut req: Request,
    next: Next<'_>,
) -> Response {
    let Some(held) = held_flash(req.headers(), cookie, key, options) else {
        return next.run(req).await;
    };
    let consumes = req.method() != Method::HEAD && !is_prefetch(req.headers());
    req.extensions_mut().insert(held.clone());

    let mut res = CURRENT.scope(held, next.run(req)).await;
    let fresh = res.extensions_mut().remove::<FreshFlash>();

    if !(consumes && is_page(&res)) {
        return res;
    }
    match fresh {
        // This page showed the held flash and flashed more: carry on only
        // the new part.
        Some(FreshFlash(fresh)) => replace_flash(&mut res, cookie, &fresh, key, options),
        None if !touches_cookie(&res, cookie) => {
            if let Ok(value) = HeaderValue::from_str(&options.removal(cookie).to_string()) {
                res.headers_mut().append(header::SET_COOKIE, value);
            }
        }
        None => {}
    }
    res
}

/// Tera functions `flash()`, `old()` and `field_errors()`. Registered on every
/// Loco Tera instance; outside a request (or without the middleware) they
/// return empty values rather than erroring.
pub(crate) mod tera_functions {
    use std::{collections::BTreeMap, sync::Arc};

    use tera::{Kwargs, State, TeraResult, Value};

    use super::{FlashData, CURRENT};

    fn current() -> Option<Arc<FlashData>> {
        CURRENT.try_with(Arc::clone).ok()
    }

    /// `flash()` is every message as a map; `flash(key="notice")` is one
    /// message, or an empty string.
    #[allow(clippy::needless_pass_by_value)]
    fn flash(kwargs: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        let data = current();
        let messages = data.as_ref().map(|data| &data.m);
        if let Some(key) = kwargs.get::<String>("key")? {
            let message = messages.and_then(|messages| messages.get(&key));
            return Ok(Value::from(message.map_or("", String::as_str)));
        }
        Ok(messages.map_or_else(
            || Value::from_serializable(&BTreeMap::<String, String>::new()),
            Value::from_serializable,
        ))
    }

    /// `old(name="title", default="")`: the submitted value before the
    /// redirect, else `default`, else an empty string.
    #[allow(clippy::needless_pass_by_value)]
    fn old(kwargs: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        let name: String = kwargs.must_get("name")?;
        let data = current();
        match data.as_ref().and_then(|data| data.i.get(&name)) {
            Some(value) => Ok(Value::from_serializable(value)),
            None => Ok(kwargs
                .get::<Value>("default")?
                .unwrap_or_else(|| Value::from(""))),
        }
    }

    /// `field_errors(name="title")`: the validation messages for a field,
    /// possibly none.
    #[allow(clippy::needless_pass_by_value)]
    fn field_errors(kwargs: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        let name: String = kwargs.must_get("name")?;
        let data = current();
        let messages = data.as_ref().and_then(|data| data.e.get(&name));
        Ok(Value::from_serializable(
            messages.map_or(&[][..], Vec::as_slice),
        ))
    }

    pub fn register(tera: &mut tera::Tera) {
        tera.register_function("flash", flash);
        tera.register_function("old", old);
        tera.register_function("field_errors", field_errors);
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, http::StatusCode};

    use super::*;
    use crate::auth::session::read_flash;

    fn data() -> FlashData {
        let mut data = FlashData::default();
        data.m.insert("notice".to_string(), "Saved <b>".to_string());
        data.e.insert(
            "title".to_string(),
            vec!["too short".to_string(), "blank".to_string()],
        );
        data.i.insert("title".to_string(), "Hi".into());
        data
    }

    fn render(template: &str, scope: Option<FlashData>) -> String {
        let mut tera = crate::tera::view_instance();
        tera.add_raw_template("t.html", template).unwrap();
        let render = || tera.render("t.html", &tera::Context::new()).unwrap();
        match scope {
            Some(data) => CURRENT.sync_scope(Arc::new(data), render),
            None => render(),
        }
    }

    fn response(status: StatusCode, content_type: Option<&str>) -> Response {
        let mut res = Response::new(Body::empty());
        *res.status_mut() = status;
        if let Some(content_type) = content_type {
            res.headers_mut()
                .insert(header::CONTENT_TYPE, content_type.parse().unwrap());
        }
        res
    }

    #[test]
    fn the_functions_read_the_request_flash() {
        let out = render(
            r#"{% for kind, msg in flash() %}{{ kind }}={{ msg }};{% endfor %}|{{ flash(key="notice") }}|{{ old(name="title") }}|{% for e in field_errors(name="title") %}{{ e }},{% endfor %}"#,
            Some(data()),
        );
        assert_eq!(
            out,
            "notice=Saved &lt;b&gt;;|Saved &lt;b&gt;|Hi|too short,blank,"
        );
    }

    #[test]
    fn old_input_is_escaped_inside_an_attribute() {
        let mut data = FlashData::default();
        data.i.insert(
            "title".to_string(),
            serde_json::Value::from(r#"a" autofocus onfocus="alert(1)"#),
        );
        let out = render(r#"<input value="{{ old(name="title") }}">"#, Some(data));
        assert!(out.contains("&quot;"), "{out}");
        assert!(!out.contains(r#"a" autofocus"#), "{out}");
        assert!(!out.contains(r#"onfocus="alert"#), "{out}");
    }

    #[test]
    fn missing_entries_are_empty_and_old_takes_a_default() {
        let out = render(
            r#"[{{ flash(key="nope") }}][{{ old(name="nope") }}][{{ old(name="nope", default="d") }}][{% for e in field_errors(name="nope") %}x{% endfor %}]"#,
            Some(data()),
        );
        assert_eq!(out, "[][][d][]");
    }

    #[test]
    fn outside_a_request_the_functions_return_empty_never_error() {
        let out = render(
            r#"[{% for k, m in flash() %}x{% endfor %}][{{ flash(key="notice") }}][{{ old(name="title") }}][{% for e in field_errors(name="title") %}x{% endfor %}]"#,
            None,
        );
        assert_eq!(out, "[][][][]");
    }

    #[test]
    fn an_app_registered_function_overrides_the_builtin() {
        fn mine(_: tera::Kwargs, _: &tera::State<'_>) -> tera::TeraResult<tera::Value> {
            Ok(tera::Value::from("mine"))
        }
        let mut tera = crate::tera::view_instance();
        tera.register_function("flash", mine);
        tera.add_raw_template("t.html", "{{ flash() }}").unwrap();
        assert_eq!(
            tera.render("t.html", &tera::Context::new()).unwrap(),
            "mine"
        );
    }

    #[test]
    fn only_html_pages_that_are_not_redirects_consume_the_flash() {
        assert!(is_page(&response(
            StatusCode::OK,
            Some("text/html; charset=utf-8")
        )));
        assert!(is_page(&response(StatusCode::NOT_FOUND, Some("text/html"))));
        assert!(!is_page(&response(
            StatusCode::SEE_OTHER,
            Some("text/html")
        )));
        assert!(!is_page(&response(
            StatusCode::OK,
            Some("application/json")
        )));
        assert!(!is_page(&response(StatusCode::OK, None)));
    }

    #[test]
    fn a_page_for_the_inertia_client_consumes_the_flash() {
        let mut res = response(StatusCode::OK, Some("application/json"));
        res.headers_mut().insert(X_INERTIA, "true".parse().unwrap());
        assert!(is_page(&res));
        *res.status_mut() = StatusCode::SEE_OTHER;
        assert!(!is_page(&res));
    }

    #[test]
    fn a_response_that_writes_or_removes_the_flash_is_recognised() {
        let mut res = response(StatusCode::OK, None);
        res.headers_mut()
            .append(header::SET_COOKIE, "s_flash=abc; Path=/".parse().unwrap());
        assert!(touches_cookie(&res, "s_flash"));
        assert!(!touches_cookie(&res, "other"));
        assert!(!touches_cookie(&res, "s"), "a prefix is not a match");

        let mut res = response(StatusCode::OK, None);
        res.headers_mut().append(
            header::SET_COOKIE,
            "s_flash=; Path=/; Max-Age=0".parse().unwrap(),
        );
        assert!(touches_cookie(&res, "s_flash"));
    }

    #[test]
    fn prefetches_are_recognised() {
        let headers = |name: &str, value: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(
                axum::http::HeaderName::from_bytes(name.as_bytes()).unwrap(),
                value.parse().unwrap(),
            );
            headers
        };
        assert!(is_prefetch(&headers("Sec-Purpose", "prefetch")));
        assert!(is_prefetch(&headers("Sec-Purpose", "prefetch;prerender")));
        assert!(is_prefetch(&headers("Purpose", "prefetch")));
        assert!(is_prefetch(&headers("X-Sec-Purpose", "prefetch")));
        assert!(is_prefetch(&headers("X-Moz", "prefetch")));
        assert!(!is_prefetch(&headers("Accept", "text/html")));
        assert!(!is_prefetch(&HeaderMap::new()));
    }

    #[test]
    fn replacing_the_flash_keeps_other_cookies() {
        let key = cookies::derive_key("flash-test-secret");
        let options = CookieOptions {
            secure: false,
            max_age: None,
        };
        let mut res = response(StatusCode::OK, Some("text/html"));
        res.headers_mut()
            .append(header::SET_COOKIE, "s=1; Path=/".parse().unwrap());
        res.headers_mut()
            .append(header::SET_COOKIE, "s_flash=old; Path=/".parse().unwrap());

        let mut fresh = FlashData::default();
        fresh.m.insert("alert".to_string(), "new".to_string());
        replace_flash(&mut res, "s_flash", &fresh, &key, &options);
        let set: Vec<&str> = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap())
            .collect();
        assert_eq!(set.len(), 2, "{set:?}");
        assert_eq!(set[0], "s=1; Path=/");
        assert!(set[1].starts_with("s_flash=") && !set[1].starts_with("s_flash=old"));
        let echoed = crate::auth::cookies::tests::echo_cookies(&res);
        let jar = SignedCookies::from_headers(&echoed, key.clone(), options.clone());
        assert_eq!(read_flash(&jar, "s_flash").unwrap(), fresh);

        replace_flash(&mut res, "s_flash", &FlashData::default(), &key, &options);
        let last = res
            .headers()
            .get_all(header::SET_COOKIE)
            .iter()
            .next_back()
            .unwrap();
        assert!(last.to_str().unwrap().starts_with("s_flash=;"), "{last:?}");
    }

    #[test]
    fn only_a_request_with_a_flash_cookie_goes_through_a_future() {
        let step = HandFlash {
            cookie: "s_flash".to_string(),
            key: cookies::derive_key("flash-test-secret"),
            options: CookieOptions {
                secure: false,
                max_age: None,
            },
        };
        let around = |cookie: &str| {
            let req = Request::builder().header(header::COOKIE, cookie);
            matches!(
                step.enter(&mut req.body(Body::empty()).unwrap()),
                Enter::Around
            )
        };
        assert!(around("a=1; s_flash=x"));
        assert!(!around("a=1; s=x"));
    }

    #[test]
    fn only_a_request_with_a_flash_cookie_gets_a_flash() {
        let key = cookies::derive_key("flash-test-secret");
        let options = CookieOptions {
            secure: false,
            max_age: None,
        };
        let with = |cookie: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(header::COOKIE, cookie.parse().unwrap());
            headers
        };
        let held = |headers: &HeaderMap| held_flash(headers, "s_flash", &key, &options);

        for headers in [HeaderMap::new(), with("s=1; other_flash=2; s_flash2=3")] {
            let counted = allocation_counter::measure(|| assert!(held(&headers).is_none()));
            assert_eq!(counted.count_total, 0, "{headers:?}");
        }
        assert!(held(&with("s_flash=not-signed")).is_none());

        let jar = SignedCookies::from_headers(&HeaderMap::new(), key.clone(), options.clone());
        let jar = add_flash_cookie(jar, &data(), "s_flash").unwrap();
        let sent = crate::auth::cookies::tests::echo_cookies(&(jar, ()).into_response());
        assert_eq!(*held(&sent).unwrap(), data());

        // Signed by this app but not readable: held, so that it is removed.
        let jar = SignedCookies::from_headers(&HeaderMap::new(), key.clone(), options.clone());
        let old = jar.options().cookie("s_flash", "old");
        let sent = crate::auth::cookies::tests::echo_cookies(&(jar.add(old), ()).into_response());
        assert_eq!(*held(&sent).unwrap(), FlashData::default());
    }
}
