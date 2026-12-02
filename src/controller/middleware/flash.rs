//! Flash messages, for the redirect after a form post.
//!
//! [`Session::flash`](crate::auth::session::Session::flash),
//! `flash_errors` and `flash_input` write a small signed cookie
//! (`<session cookie name>_flash`). This middleware reads it on the next
//! request, so handlers get it through the
//! [`Flash`](crate::auth::session::Flash) extractor and templates through
//! the `flash()`, `old()` and `field_errors()` Tera functions, then removes
//! it once a page has had the chance to show it.
//!
//! A flash is consumed by the first response that is not a redirect and is
//! `text/html`. It therefore survives a redirect chain, and a JSON, image or
//! asset request that happens in between, and is shown exactly once (Phoenix's
//! rule; Rails' "the very next request" loses flashes to a favicon hit).
//!
//! Part of [`default_middleware_stack`](super::default_middleware_stack);
//! active when `auth.session` is configured and does nothing for a request
//! without a flash cookie. An app that builds its own stack in
//! [`Hooks::middlewares`](crate::app::Hooks::middlewares) must keep it for
//! the extractor and the Tera functions to see anything.

use axum::{
    extract::Request,
    http::{header, HeaderValue},
    middleware::{from_fn, Next},
    response::Response,
    Router as AXRouter,
};
use serde::Serialize;

use crate::{
    app::AppContext,
    auth::{
        cookies::{self, CookieOptions, Key, SignedCookies},
        session::{flash_cookie_name, FlashData, Session},
    },
    controller::middleware::MiddlewareLayer,
    Result,
};

tokio::task_local! {
    static CURRENT: FlashData;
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
            cookies::key(ctx).ok()
        } else {
            None
        };
        Self {
            enable: key.is_some(),
            cookie: flash_cookie_name(&Session::cookie_name(ctx)),
            key,
            options: CookieOptions::from_config(&ctx.config),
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

    fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
        let Some(key) = self.key.clone() else {
            return Ok(app);
        };
        let settings = std::sync::Arc::new((self.cookie.clone(), key, self.options.clone()));
        Ok(app.layer(from_fn(move |req: Request, next: Next| {
            let settings = settings.clone();
            async move { run(&settings.0, &settings.1, &settings.2, req, next).await }
        })))
    }
}

/// Whether `res` writes (not removes) the cookie `name`.
fn sets_cookie(res: &Response, name: &str) -> bool {
    let prefix = format!("{name}=");
    let removal = format!("{name}=;");
    res.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|v| v.starts_with(&prefix) && !v.starts_with(&removal))
}

/// Whether `res` is a page that could have shown the flash.
fn is_page(res: &Response) -> bool {
    !res.status().is_redirection()
        && res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.trim_start().to_ascii_lowercase().starts_with("text/html"))
}

async fn run(
    cookie: &str,
    key: &Key,
    options: &CookieOptions,
    mut req: Request,
    next: Next,
) -> Response {
    let jar = SignedCookies::from_headers(req.headers(), key.clone(), options.clone());
    let held = jar.get(cookie);
    let data = held
        .as_ref()
        .and_then(|c| cookies::unseal::<FlashData>(c.value()))
        .unwrap_or_default();
    req.extensions_mut().insert(data.clone());

    let mut res = CURRENT.scope(data, next.run(req)).await;

    if held.is_some()
        && is_page(&res)
        && !sets_cookie(&res, cookie)
        && let Ok(value) = HeaderValue::from_str(&options.removal(cookie).to_string())
    {
        res.headers_mut().append(header::SET_COOKIE, value);
    }
    res
}

/// Tera functions `flash()`, `old()` and `field_errors()`. Registered on every
/// Loco Tera instance; outside a request (or without the middleware) they
/// return empty values rather than erroring.
pub(crate) mod tera_functions {
    use tera::{Kwargs, State, TeraResult, Value};

    use super::{FlashData, CURRENT};

    fn current() -> FlashData {
        CURRENT.try_with(Clone::clone).unwrap_or_default()
    }

    /// `flash()` is every message as a map; `flash(key="notice")` is one
    /// message, or an empty string.
    #[allow(clippy::needless_pass_by_value)]
    fn flash(kwargs: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        let data = current();
        match kwargs.get::<String>("key")? {
            Some(key) => Ok(Value::from(data.m.get(&key).cloned().unwrap_or_default())),
            None => Ok(Value::from_serializable(&data.m)),
        }
    }

    /// `old(name="title", default="")`: the submitted value before the
    /// redirect, else `default`, else an empty string.
    #[allow(clippy::needless_pass_by_value)]
    fn old(kwargs: Kwargs, _: &State<'_>) -> TeraResult<Value> {
        let name: String = kwargs.must_get("name")?;
        match current().i.get(&name) {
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
        let messages = current().e.get(&name).cloned().unwrap_or_default();
        Ok(Value::from_serializable(&messages))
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
        let mut tera = crate::tera::instance();
        tera.add_raw_template("t.html", template).unwrap();
        let render = || tera.render("t.html", &tera::Context::new()).unwrap();
        match scope {
            Some(data) => CURRENT.sync_scope(data, render),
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
        let mut tera = crate::tera::instance();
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
    fn a_response_that_writes_a_new_flash_is_told_from_one_that_removes_it() {
        let mut res = response(StatusCode::OK, None);
        res.headers_mut()
            .append(header::SET_COOKIE, "s_flash=abc; Path=/".parse().unwrap());
        assert!(sets_cookie(&res, "s_flash"));
        assert!(!sets_cookie(&res, "other"));

        let mut res = response(StatusCode::OK, None);
        res.headers_mut().append(
            header::SET_COOKIE,
            "s_flash=; Path=/; Max-Age=0".parse().unwrap(),
        );
        assert!(!sets_cookie(&res, "s_flash"));
    }
}
