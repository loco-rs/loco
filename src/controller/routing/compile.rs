//! Turns the drawn routes into an axum router, once, at boot: check them all,
//! group them by path, dispatch constrained paths, wrap layers and add each
//! route's [`RouteInfo`].

use std::{borrow::Cow, collections::HashMap, fmt, sync::Arc};

use axum::{
    extract::{FromRequestParts, RawPathParams, Request},
    http::{header, request::Parts, HeaderValue, Method, StatusCode},
    middleware::{from_fn, Next},
    response::{IntoResponse, Response},
    routing::MethodRouter,
    Router,
};
use regex::Regex;
use tower::ServiceExt;

use super::{
    args::{needs, Needs},
    host::subdomain,
    pattern::{Pattern, Segment},
    route::{Constraint, Endpoint, RequestPredicate, Route},
    verbs::Verbs,
};
use crate::{app::AppContext, controller::route_info::RouteInfo, Error, Result};

/// What checking the routes found: errors stop the boot, warnings are
/// logged once. Each line names the `file:line` of the routes involved.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RouteCheck {
    errors: Vec<String>,
    warnings: Vec<String>,
}

impl RouteCheck {
    /// The problems that stop the boot.
    #[must_use]
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    /// The problems that are only logged.
    #[must_use]
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// Whether there is no error (warnings may remain).
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }

    /// Errors as one `Err`, every one of them listed.
    ///
    /// # Errors
    ///
    /// When any check failed.
    pub fn into_result(self) -> Result<Vec<String>> {
        if self.errors.is_empty() {
            Ok(self.warnings)
        } else {
            Err(Error::Message(self.error_message()))
        }
    }

    /// The errors as one block of text.
    pub(crate) fn error_message(&self) -> String {
        block("route errors", &self.errors)
    }

    /// The warnings as one block of text.
    pub(crate) fn warning_message(&self) -> String {
        block("route warnings", &self.warnings)
    }
}

impl fmt::Display for RouteCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if !self.errors.is_empty() {
            parts.push(self.error_message());
        }
        if !self.warnings.is_empty() {
            parts.push(self.warning_message());
        }
        f.write_str(&parts.join("\n"))
    }
}

fn block(title: &str, lines: &[String]) -> String {
    let mut out = format!("{title} ({}):", lines.len());
    for line in lines {
        out.push_str("\n  - ");
        out.push_str(line);
    }
    out
}

/// `GET /posts/{id} (posts#show at src/routes.rs:7)`.
fn describe(route: &Route) -> String {
    let what = match route.endpoint() {
        Endpoint::Handler(_) => {
            let action = route.to_action();
            if action.is_empty() {
                "a closure".to_string()
            } else {
                action
            }
        }
        Endpoint::Redirect(r) => format!("redirect to {}", r.to()),
        Endpoint::Mount(_) => "mount".to_string(),
    };
    format!(
        "{} {} ({what} at {})",
        route.verbs(),
        route.path(),
        at(route)
    )
}

fn at(route: &Route) -> String {
    format!("{}:{}", route.source().file(), route.source().line())
}

/// The regex a param constraint compiles to: anchored, so it must match the
/// whole value, as in Rails, and with `\d`, `\w` and `\s` for ASCII only, as
/// in Ruby. `\d+` then admits what an integer parses from.
pub(super) fn anchored(regex: &str) -> std::result::Result<Regex, regex::Error> {
    let mut ascii = String::with_capacity(regex.len());
    let mut chars = regex.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            ascii.push(c);
            continue;
        }
        match chars.next() {
            Some('d') => ascii.push_str("[0-9]"),
            Some('D') => ascii.push_str("[^0-9]"),
            Some('w') => ascii.push_str("[0-9A-Za-z_]"),
            Some('W') => ascii.push_str("[^0-9A-Za-z_]"),
            Some('s') => ascii.push_str(r"[\t\n\x0B\x0C\r\x20]"),
            Some('S') => ascii.push_str(r"[^\t\n\x0B\x0C\r\x20]"),
            other => {
                ascii.push('\\');
                ascii.extend(other);
            }
        }
    }
    Regex::new(&format!("^(?:{ascii})$"))
}

/// The arguments of the route's handler that its path cannot fill. They
/// would answer every request with a 500.
fn unfilled(route: &Route) -> Vec<String> {
    let Endpoint::Handler(handler) = route.endpoint() else {
        return Vec::new();
    };
    let params: Vec<&str> = route.path().params().collect();
    let count = |n: usize| format!("{n} path parameter{}", if n == 1 { "" } else { "s" });
    needs(handler.args())
        .into_iter()
        .filter_map(|needs| match needs {
            Needs::Params(n) if n != params.len() => Some(format!(
                "the handler takes {}, and the path has {}",
                count(n),
                if params.is_empty() {
                    "none".to_string()
                } else {
                    format!("{} ({})", params.len(), params.join(", "))
                }
            )),
            #[cfg(loco_db)]
            Needs::Key if !params.contains(&route.param_name()) => Some(format!(
                "`Record` reads `{{{}}}`, which the path does not have",
                route.param_name()
            )),
            _ => None,
        })
        .collect()
}

/// Whether `path/` is served as `path`, as Rails does. The root has no other
/// spelling, a glob takes the slash as part of its value, and a mount
/// routes its own paths.
fn takes_slash(route: &Route) -> bool {
    !matches!(route.endpoint(), Endpoint::Mount(_))
        && matches!(
            route.path().segments().last(),
            Some(Segment::Static(_) | Segment::Param(_))
        )
}

/// The router lets the last parameter of `/posts/{id}/` be empty; `/posts//`
/// names no post.
async fn refuse_empty_last(request: Request, next: Next) -> Response {
    if request.uri().path().ends_with("//") {
        return StatusCode::NOT_FOUND.into_response();
    }
    next.run(request).await
}

/// Whether `general` matches every path `specific` matches.
fn covers(general: &[Segment], specific: &[Segment]) -> bool {
    for (n, seg) in general.iter().enumerate() {
        match (seg, specific.get(n)) {
            (Segment::Glob(_), _) => return specific.len() > n,
            (Segment::Static(text), Some(Segment::Static(other))) if other == text => {}
            (Segment::Param(_), Some(Segment::Static(_) | Segment::Param(_))) => {}
            _ => return false,
        }
    }
    general.len() == specific.len()
}

/// Two routes on one path that answer one verb, where the first does not
/// leave the second anything: both unconstrained, and both `ANY` or both
/// naming the verb (a named verb next to `ANY` wins, as axum serves it).
fn clash(a: &Route, b: &Route) -> bool {
    a.verbs().overlaps(b.verbs()) && a.verbs().is_any() == b.verbs().is_any()
}

/// Runs every check over `routes` and returns all that failed together.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn check(routes: &[Route]) -> RouteCheck {
    let mut report = RouteCheck::default();

    for route in routes {
        for problem in route.path().problems() {
            report
                .errors
                .push(format!("{}: {problem}", describe(route)));
        }
        if route.verbs().is_empty() {
            report
                .errors
                .push(format!("{}: the route answers no verb", describe(route)));
        }
        if let Endpoint::Redirect(redirect) = route.endpoint() {
            if !(300..400).contains(&redirect.status()) {
                report.errors.push(format!(
                    "{}: {} is not a redirect status (3xx)",
                    describe(route),
                    redirect.status()
                ));
            }
            for param in redirect.to().params() {
                if !route.path().has_param(param) {
                    report.errors.push(format!(
                        "{}: the target needs `{{{param}}}`, which {} does not have",
                        describe(route),
                        route.path()
                    ));
                }
            }
            for problem in redirect.to().problems() {
                report
                    .errors
                    .push(format!("{}: target: {problem}", describe(route)));
            }
        }
        for problem in unfilled(route) {
            report
                .errors
                .push(format!("{}: {problem}", describe(route)));
        }
        for constraint in route.constraints() {
            if let Constraint::Param { name, regex } = constraint {
                if let Err(err) = anchored(regex) {
                    report.errors.push(format!(
                        "{}: the constraint on `{name}` is not a valid regex: {err}",
                        describe(route)
                    ));
                }
                if !route.path().has_param(name) {
                    report.errors.push(format!(
                        "{}: the constraint on `{name}` names no parameter of the path",
                        describe(route)
                    ));
                }
            }
        }
    }

    // Names.
    let mut names: HashMap<&str, &Route> = HashMap::new();
    for route in routes {
        if let Some(name) = route.route_name() {
            if let Some(first) = names.get(name) {
                report.errors.push(format!(
                    "the name `{name}` is taken twice: {} and {}. Name one of them something \
                     else with `.name(\"..\")`",
                    describe(first),
                    describe(route)
                ));
            } else {
                names.insert(name, route);
            }
        }
    }

    // One verb drawn twice on one path.
    let groups = group(routes);
    for (_, members) in &groups {
        for (i, a) in members.iter().enumerate() {
            for b in &members[i + 1..] {
                if !clash(a, b) {
                    continue;
                }
                if a.constraints().is_empty() && b.constraints().is_empty() {
                    report.errors.push(format!(
                        "{} {} is drawn twice: {} and {}",
                        a.verbs(),
                        a.path(),
                        describe(a),
                        describe(b)
                    ));
                } else if a.constraints().is_empty() {
                    report.warnings.push(format!(
                        "{} is never reached: {} comes first and has no constraint",
                        describe(b),
                        describe(a)
                    ));
                }
            }
        }
    }

    // Paths the router refuses: two patterns one request matches, a mount
    // over a route. Inserting them into the same router axum uses collects
    // every conflict where axum would stop at the first.
    let mut matcher = matchit::Router::<&Route>::new();
    let mut root_mount: Option<&Route> = None;
    for (path, members) in &groups {
        let route = members[0];
        if !route.path().problems().is_empty() {
            continue;
        }
        let mut insert = |p: String| match matcher.insert(p, route) {
            Ok(()) => true,
            Err(matchit::InsertError::Conflict { with }) => {
                let other = matcher
                    .at(&with)
                    .map_or_else(|_| with.clone(), |m| describe(m.value));
                report.errors.push(format!(
                    "{} and {other} match the same requests",
                    describe(route)
                ));
                false
            }
            Err(err) => {
                report.errors.push(format!("{}: {err}", describe(route)));
                false
            }
        };
        if matches!(route.endpoint(), Endpoint::Mount(_)) {
            if route.path().as_str() == "/" {
                if let Some(first) = root_mount {
                    report.errors.push(format!(
                        "two mounts at the root: {} and {}",
                        describe(first),
                        describe(route)
                    ));
                }
                root_mount = Some(route);
                continue;
            }
            insert((*path).to_string());
            insert(format!("{path}/{{*__mount_tail}}"));
        } else {
            // One mistake, one error.
            let inserted = insert((*path).to_string());
            if inserted && takes_slash(route) {
                insert(format!("{path}/"));
            }
        }
    }

    // Declaration order: Rails takes the first route that matches; axum the
    // most specific. Warn where they differ.
    for (i, a) in routes.iter().enumerate() {
        if !matches!(a.endpoint(), Endpoint::Mount(_)) && a.path().problems().is_empty() {
            for b in &routes[i + 1..] {
                if matches!(b.endpoint(), Endpoint::Mount(_))
                    || !b.path().problems().is_empty()
                    || !a.verbs().overlaps(b.verbs())
                    || a.path() == b.path()
                {
                    continue;
                }
                if covers(a.path().segments(), b.path().segments())
                    && !covers(b.path().segments(), a.path().segments())
                {
                    report.warnings.push(format!(
                        "{} is drawn after {}, which also matches it: Rails would run the \
                         first, Loco runs the more specific one",
                        describe(b),
                        describe(a)
                    ));
                }
            }
        }
    }

    report
}

/// Routes grouped by path, in the order the paths first appear. Mounts are
/// their own group.
fn group(routes: &[Route]) -> Vec<(&str, Vec<&Route>)> {
    let mut groups: Vec<(&str, Vec<&Route>)> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for route in routes {
        let path = route.path().as_str();
        if matches!(route.endpoint(), Endpoint::Mount(_)) {
            groups.push((path, vec![route]));
            continue;
        }
        if let Some(&i) = index.get(path) {
            groups[i].1.push(route);
        } else {
            index.insert(path, groups.len());
            groups.push((path, vec![route]));
        }
    }
    groups
}

/// Checks `routes` and builds the router that serves them. Warnings are
/// logged; errors are returned together.
///
/// # Errors
///
/// When any check fails; the error lists every failure.
pub fn compile(routes: &[Route], ctx: &AppContext) -> Result<Router<AppContext>> {
    let warnings = check(routes).into_result()?;
    if !warnings.is_empty() {
        tracing::warn!("{}", block("route warnings", &warnings));
    }

    let mut app = Router::new();
    for (path, members) in group(routes) {
        if let [route] = members.as_slice()
            && let Endpoint::Mount(mount) = route.endpoint()
        {
            let mut mounted = mount.router().clone();
            for layer in route.layers().iter().rev() {
                mounted = layer.wrap_router(mounted);
            }
            app = if path == "/" {
                app.fallback_service(mounted)
            } else {
                app.nest_service(path, mounted)
            };
            continue;
        }
        let method = if members.iter().all(|r| r.constraints().is_empty()) {
            unconstrained(&members, ctx)
        } else {
            dispatcher(&members, ctx)?
        };
        if takes_slash(members[0]) {
            let slashed = if matches!(members[0].path().segments().last(), Some(Segment::Param(_)))
            {
                method.clone().layer(from_fn(refuse_empty_last))
            } else {
                method.clone()
            };
            app = app.route(&format!("{path}/"), slashed);
        }
        app = app.route(path, method);
    }
    Ok(app)
}

/// The routes of one path, by verb.
///
/// A form's `POST` that names its method (`method_override`) is routed as a
/// `POST`. What answers a `POST` here hands it on to the handler of the method
/// it names.
fn unconstrained(members: &[&Route], ctx: &AppContext) -> MethodRouter<AppContext> {
    let merge = |routers: Vec<MethodRouter<AppContext>>| {
        routers
            .into_iter()
            .reduce(MethodRouter::merge)
            .unwrap_or_default()
    };
    let routers: Vec<_> = members.iter().map(|r| method_router(r, None)).collect();
    let answers = |verbs| members.iter().any(|r| r.verbs().overlaps(verbs));
    if !answers(Verbs::POST | Verbs::PATCH | Verbs::PUT | Verbs::DELETE) {
        return merge(routers);
    }
    let siblings = merge(routers.clone()).with_state(ctx.clone());
    if !answers(Verbs::POST) {
        // `any`, for the `Allow` of a `405` to be the siblings' own.
        return merge(routers).merge(axum::routing::any_service(siblings));
    }
    // The other routes are clones, which share what their layers keep.
    merge(
        members
            .iter()
            .zip(routers)
            .map(|(route, router)| {
                if route.verbs().contains(Verbs::POST) {
                    method_router(route, Some(siblings.clone()))
                } else {
                    router
                }
            })
            .collect(),
    )
}

/// One route's method router: its endpoint, wrapped in its layers
/// (outermost first), with its [`RouteInfo`] around them all.
fn method_router(route: &Route, siblings: Option<MethodRouter>) -> MethodRouter<AppContext> {
    let mut method = match route.endpoint() {
        Endpoint::Handler(handler) => handler.method_router(route.verbs()),
        Endpoint::Redirect(redirect) => {
            redirect_router(redirect.to().clone(), redirect.status(), route.verbs())
        }
        Endpoint::Mount(_) => unreachable!("mounts are not method routes"),
    };
    for layer in route.layers().iter().rev() {
        method = layer.wrap_method(method);
    }
    let info = matches!(route.endpoint(), Endpoint::Handler(_)).then(|| {
        let info = RouteInfo::new(route.controller(), route.action())
            .with_param(route.param_name())
            .with_defaults(route.default_params().to_vec());
        match route.route_name() {
            Some(name) => info.with_name(name.to_string()),
            None => info,
        }
    });
    crate::instrumentation::instrument(method, info, siblings)
}

fn redirect_router(to: Pattern, status: u16, verbs: Verbs) -> MethodRouter<AppContext> {
    let to = Arc::new(to);
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::MOVED_PERMANENTLY);
    let handler = move |request: Request| {
        let to = to.clone();
        async move {
            let (mut parts, _) = request.into_parts();
            let params = RawPathParams::from_request_parts(&mut parts, &())
                .await
                .ok();
            let filled = to.fill(|name| {
                params
                    .as_ref()?
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            });
            filled
                .ok()
                .and_then(|url| crate::controller::format::location(&url).ok())
                .map_or_else(
                    || StatusCode::NOT_FOUND.into_response(),
                    |location| (status, [(header::LOCATION, location)]).into_response(),
                )
        }
    };
    match verbs.filter() {
        Some(filter) => axum::routing::on(filter, handler),
        None => axum::routing::any(handler),
    }
}

/// One route of a constrained path, ready to be tried.
struct Candidate {
    verbs: Verbs,
    params: Vec<(Cow<'static, str>, Regex)>,
    requests: Vec<RequestPredicate>,
    service: MethodRouter,
}

impl Candidate {
    fn passes(&self, parts: &Parts, params: Option<&RawPathParams>) -> bool {
        self.params.iter().all(|(name, regex)| {
            params
                .and_then(|params| params.iter().find(|(key, _)| key == name))
                .is_some_and(|(_, value)| regex.is_match(value))
        }) && self.requests.iter().all(|check| check(parts))
    }
}

/// A path whose routes have constraints: one handler that runs the first
/// route, in declaration order, whose verb and constraints pass. When a route
/// answers the verb but none passes, the answer is 404, as in Rails.
fn dispatcher(members: &[&Route], ctx: &AppContext) -> Result<MethodRouter<AppContext>> {
    let mut candidates = Vec::with_capacity(members.len());
    for route in members {
        let mut params = Vec::new();
        let mut requests: Vec<RequestPredicate> = Vec::new();
        for constraint in route.constraints() {
            match constraint {
                Constraint::Param { name, regex } => {
                    params.push((
                        name.clone(),
                        anchored(regex).map_err(|err| Error::Message(err.to_string()))?,
                    ));
                }
                Constraint::Subdomain(name) => {
                    let name = name.clone();
                    requests.push(Arc::new(move |parts: &Parts| subdomain(parts, 1) == name));
                }
                Constraint::Request(check) => requests.push(check.clone()),
            }
        }
        candidates.push(Candidate {
            verbs: route.verbs(),
            params,
            requests,
            service: method_router(route, None).with_state(ctx.clone()),
        });
    }
    let candidates: Arc<[Candidate]> = candidates.into();
    Ok(axum::routing::any(move |request: Request| {
        let candidates = candidates.clone();
        async move { dispatch(&candidates, request).await }
    }))
}

async fn dispatch(candidates: &[Candidate], request: Request) -> Response {
    let (mut parts, body) = request.into_parts();
    let params = RawPathParams::from_request_parts(&mut parts, &())
        .await
        .ok();
    let mut answers_verb = false;
    for candidate in candidates {
        if !candidate.verbs.allows(&parts.method) {
            continue;
        }
        answers_verb = true;
        if candidate.passes(&parts, params.as_ref()) {
            let request = Request::from_parts(parts, body);
            return match candidate.service.clone().oneshot(request).await {
                Ok(response) => response,
                Err(never) => match never {},
            };
        }
    }
    if answers_verb {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mut allow: Vec<Method> = Vec::new();
    for candidate in candidates {
        for method in candidate.verbs.methods() {
            // A GET route answers HEAD too, as axum's own `Allow` says.
            let head = (method == Method::GET).then_some(Method::HEAD);
            for method in std::iter::once(method).chain(head) {
                if !allow.contains(&method) {
                    allow.push(method);
                }
            }
        }
    }
    let allow = allow
        .iter()
        .map(Method::as_str)
        .collect::<Vec<_>>()
        .join(",");
    let mut response = StatusCode::METHOD_NOT_ALLOWED.into_response();
    if let Ok(value) = HeaderValue::from_str(&allow) {
        response.headers_mut().insert(header::ALLOW, value);
    }
    response
}

#[cfg(test)]
mod tests {
    use axum::{
        body::Body,
        extract::Path,
        http::{HeaderName, Request as HttpRequest},
        Router,
    };
    use tower_http::set_header::SetResponseHeaderLayer;

    use super::*;
    use crate::controller::RouteSet;

    mod controllers {
        pub mod posts {
            use crate::controller::RouteInfo;

            pub async fn index() -> &'static str {
                "index"
            }
            pub async fn create() -> &'static str {
                "create"
            }
            pub async fn show(info: RouteInfo) -> String {
                format!(
                    "{}#{} {} {}",
                    info.controller(),
                    info.action(),
                    info.name().unwrap_or("-"),
                    info.param()
                )
            }
            pub async fn by_slug() -> &'static str {
                "by_slug"
            }
            pub async fn new() -> &'static str {
                "new"
            }
        }
    }
    use controllers::posts;

    async fn serve(routes: RouteSet) -> Router {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        routes.into_router(&ctx).unwrap().with_state(ctx)
    }

    async fn call(app: &Router, method: &str, uri: &str) -> (StatusCode, String, Response) {
        call_with(app, HttpRequest::builder().method(method).uri(uri)).await
    }

    async fn call_with(
        app: &Router,
        request: axum::http::request::Builder,
    ) -> (StatusCode, String, Response) {
        let response = app
            .clone()
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        let text = String::from_utf8_lossy(&bytes).to_string();
        (status, text, Response::from_parts(parts, Body::empty()))
    }

    fn header(name: &'static str, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
        SetResponseHeaderLayer::overriding(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        )
    }

    #[tokio::test]
    async fn serves_one_path_with_its_verbs_merged() {
        let mut routes = RouteSet::new();
        routes.get("/posts", posts::index).name("posts");
        routes.post("/posts", posts::create);
        let app = serve(routes).await;

        assert_eq!(call(&app, "GET", "/posts").await.1, "index");
        assert_eq!(call(&app, "POST", "/posts").await.1, "create");
        assert_eq!(call(&app, "HEAD", "/posts").await.0, StatusCode::OK);
        assert_eq!(
            call(&app, "PUT", "/posts").await.0,
            StatusCode::METHOD_NOT_ALLOWED
        );
        assert_eq!(call(&app, "GET", "/nope").await.0, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn every_request_carries_its_route_info() {
        let mut routes = RouteSet::new();
        routes.namespace("api", |api| {
            api.get("/posts/{slug}", posts::show)
                .name("post")
                .param("slug");
        });
        routes.get("/plain/{id}", posts::show);
        let app = serve(routes).await;

        assert_eq!(
            call(&app, "GET", "/api/posts/hello").await.1,
            "posts#show api_post slug"
        );
        assert_eq!(call(&app, "GET", "/plain/1").await.1, "posts#show - id");
    }

    #[tokio::test]
    async fn constrained_paths_run_the_first_route_that_passes() {
        let mut routes = RouteSet::new();
        routes
            .get("/posts/{id}", posts::show)
            .constraint("id", r"\d+");
        routes.get("/posts/{id}", posts::by_slug);
        routes
            .get("/beta", posts::new)
            .constraint_fn(|parts| parts.headers.contains_key("x-beta"));
        routes.post("/beta", posts::create);
        let app = serve(routes).await;

        let (status, body, _) = call(&app, "GET", "/posts/42").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.ends_with("#show - id"), "{body}");
        // Anchored: `\d+` does not match part of `4a`.
        assert_eq!(call(&app, "GET", "/posts/4a").await.1, "by_slug");

        assert_eq!(call(&app, "GET", "/beta").await.0, StatusCode::NOT_FOUND);
        let (status, body, _) =
            call_with(&app, HttpRequest::get("/beta").header("x-beta", "1")).await;
        assert_eq!((status, body.as_str()), (StatusCode::OK, "new"));
        assert_eq!(call(&app, "POST", "/beta").await.1, "create");
        let (status, _, response) = call(&app, "DELETE", "/beta").await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
        assert_eq!(response.headers()[header::ALLOW], "GET,HEAD,POST");
    }

    #[tokio::test]
    async fn scope_layers_wrap_only_their_routes() {
        let mut routes = RouteSet::new();
        routes.namespace("admin", |admin| {
            admin.layer(header("x-admin", "yes"));
            admin.get("/stats", posts::index);
            admin
                .get("/posts", posts::index)
                .layer(header("x-route", "yes"));
        });
        routes.get("/public", posts::index);
        let app = serve(routes).await;

        let (_, _, stats) = call(&app, "GET", "/admin/stats").await;
        assert_eq!(stats.headers()["x-admin"], "yes");
        assert!(!stats.headers().contains_key("x-route"));
        let (_, _, posts) = call(&app, "GET", "/admin/posts").await;
        assert_eq!(posts.headers()["x-admin"], "yes");
        assert_eq!(posts.headers()["x-route"], "yes");
        let (_, _, public) = call(&app, "GET", "/public").await;
        assert!(!public.headers().contains_key("x-admin"));
    }

    #[tokio::test]
    async fn redirects_fill_the_target() {
        let mut routes = RouteSet::new();
        routes.redirect("/articles/{id}", "/posts/{id}", 301);
        routes.redirect("/old", "/", 302);
        let app = serve(routes).await;

        let (status, _, response) = call(&app, "GET", "/articles/a%20b").await;
        assert_eq!(status, StatusCode::MOVED_PERMANENTLY);
        assert_eq!(response.headers()[header::LOCATION], "/posts/a%20b");
        let (status, _, response) = call(&app, "GET", "/old").await;
        assert_eq!(status, StatusCode::FOUND);
        assert_eq!(response.headers()[header::LOCATION], "/");
    }

    #[tokio::test]
    async fn mounts_serve_under_their_path() {
        let jobs = Router::new().route("/", axum::routing::get(|| async { "jobs" }));
        let mut routes = RouteSet::new();
        routes.namespace("admin", |admin| {
            admin.layer(header("x-admin", "yes"));
            admin.mount("/jobs", jobs);
        });
        routes.mount("/", Router::new().fallback(|| async { "spa" }));
        routes.get("/posts", posts::index);
        let app = serve(routes).await;

        let (_, body, response) = call(&app, "GET", "/admin/jobs").await;
        assert_eq!(body, "jobs");
        assert_eq!(response.headers()["x-admin"], "yes");
        assert_eq!(call(&app, "GET", "/posts").await.1, "index");
        assert_eq!(call(&app, "GET", "/anything/else").await.1, "spa");
    }

    #[test]
    fn every_error_is_reported_with_its_source() {
        let mut routes = RouteSet::new();
        routes.get("/posts", posts::index).name("posts");
        routes.get("/posts", posts::create).name("posts");
        routes.get("/a/{x}", posts::index);
        routes.get("/a/{y}", posts::index);
        routes.get("/old/:id", posts::index);
        routes.redirect("/r", "/posts/{id}", 301);
        routes.redirect("/s", "/", 200);
        routes.get("/c/{id}", posts::index).constraint("id", "(");
        routes.on(Verbs::NONE, "/none", posts::index);
        let check = routes.check();
        let errors = check.errors().join("\n");

        assert!(errors.contains("GET /posts is drawn twice"), "{errors}");
        assert!(
            errors.contains("the name `posts` is taken twice"),
            "{errors}"
        );
        assert!(errors.contains("`.name("), "{errors}");
        assert!(errors.contains("match the same requests"), "{errors}");
        assert!(errors.contains("axum 0.7"), "{errors}");
        assert!(errors.contains("the target needs `{id}`"), "{errors}");
        assert!(errors.contains("200 is not a redirect status"), "{errors}");
        assert!(errors.contains("not a valid regex"), "{errors}");
        assert!(errors.contains("answers no verb"), "{errors}");
        assert!(errors.contains("compile.rs:"), "{errors}");
        assert_eq!(check.errors().len(), 8, "{errors}");
    }

    #[tokio::test]
    async fn errors_stop_the_build() {
        let mut routes = RouteSet::new();
        routes.get("/posts", posts::index);
        routes.get("/posts", posts::create);
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let err = routes.into_router(&ctx).unwrap_err().to_string();
        assert!(err.contains("route errors (1)"), "{err}");
    }

    #[test]
    fn warnings_cover_order() {
        let mut routes = RouteSet::new();
        routes.get("/posts/{id}", posts::show);
        routes.get("/posts/new", posts::new);
        routes.get("/files/{*path}", posts::index);
        routes.get("/files/readme", posts::index);
        routes.get("/y/{id}", posts::index);
        routes.get("/y/{id}", posts::show).constraint("id", r"\d+");
        routes.get("/posts", posts::index);
        routes.any("/posts", posts::index);
        let check = routes.check();
        assert!(check.is_ok(), "{check}");
        let warnings = check.warnings().join("\n");
        assert!(
            warnings.contains("GET /posts/new (posts#new at"),
            "{warnings}"
        );
        assert!(warnings.contains("GET /files/readme"), "{warnings}");
        assert!(warnings.contains("is never reached"), "{warnings}");
        assert_eq!(check.warnings().len(), 3, "{warnings}");
    }

    #[test]
    fn a_constraint_on_a_parameter_the_path_lacks_is_an_error() {
        let mut routes = RouteSet::new();
        routes
            .get("/x/{id}", posts::show)
            .constraint("slug", "[a-z]+");
        routes.resources(
            crate::resources!(posts, only: [index, show])
                .constraint("id", r"\d+")
                .constraint("ident", r"\d+"),
        );
        // Rails leaves `id` alone on a resource drawn without members.
        routes.namespace("other", |routes| {
            routes.resources(crate::resources!(posts, only: [index]).constraint("id", r"\d+"));
        });
        let check = routes.check();
        let errors = check.errors().join("\n");
        assert!(errors.contains("GET /x/{id} (posts#show at"), "{errors}");
        assert!(
            errors.contains("the constraint on `slug` names no parameter"),
            "{errors}"
        );
        assert!(
            errors.contains("the constraint on `ident` names no parameter"),
            "{errors}"
        );
        assert_eq!(check.errors().len(), 2, "{errors}");
    }

    #[test]
    fn a_handler_whose_path_arguments_do_not_fit_the_route_is_an_error() {
        use serde::Deserialize;

        #[derive(Deserialize)]
        struct Fields {
            #[allow(dead_code)]
            id: i64,
        }
        async fn none() {}
        async fn one(Path(_): Path<i64>) {}
        async fn text(_: Method, Path(_): Path<String>) {}
        async fn uuid(Path(_): Path<uuid::Uuid>) {}
        async fn single(Path(_): Path<(i64,)>) {}
        async fn two(Path(_): Path<(i64, String)>) {}
        async fn fields(Path(_): Path<Fields>) {}
        async fn map(Path(_): Path<HashMap<String, String>>) {}
        async fn list(Path(_): Path<Vec<String>>) {}
        async fn maybe(_: Option<Path<i64>>) {}

        let mut fits = RouteSet::new();
        fits.get("/a", none);
        // A parameter nobody reads is fine, as in Rails.
        fits.get("/b/{id}", none);
        fits.get("/c/{id}", one);
        fits.get("/d/{*rest}", text);
        fits.get("/e/{id}", uuid);
        fits.get("/f/{id}", single);
        fits.get("/g/{id}/{slug}", two);
        fits.get("/h/{id}/{slug}", fields);
        fits.get("/i/{id}/{slug}", map);
        fits.get("/j/{id}/{slug}", list);
        fits.get("/k", maybe);
        assert_eq!(fits.check().errors(), &[] as &[String]);

        let mut wrong = RouteSet::new();
        wrong.get("/a", one);
        wrong.get("/b/{id}/{slug}", one);
        wrong.get("/c", text);
        wrong.get("/d/{id}", two);
        wrong.get("/e/{id}/{slug}", uuid);
        wrong.get("/f/{id}/{slug}", single);
        let check = wrong.check();
        let errors = check.errors();
        assert_eq!(errors.len(), 6, "{errors:#?}");
        assert!(
            errors[0].contains("takes 1 path parameter, and the path has none"),
            "{errors:#?}"
        );
        assert!(
            errors[3].contains("takes 2 path parameters, and the path has 1 (id)"),
            "{errors:#?}"
        );
    }

    #[cfg(loco_db)]
    #[loco_orm::model(crate = loco_orm)]
    pub struct Page {
        pub id: loco_orm::Id<Page>,
    }

    #[cfg(loco_db)]
    #[test]
    fn typed_ids_and_records_are_checked_against_the_path() {
        use loco_orm::Id;

        use crate::controller::extractor::record::Record;

        async fn by_id(Path(_): Path<Id<Page>>) {}
        async fn two(Path(_): Path<(Id<Page>, Id<Page, String>)>) {}
        async fn record(Record(_): Record<Page>) {}

        let mut routes = RouteSet::new();
        routes.get("/a/{id}", by_id);
        routes.get("/b/{x}/{y}", two);
        routes.get("/c/{page_id}/{id}", record);
        routes.get("/d/{page_id}", record).param("page_id");
        assert_eq!(routes.check().errors(), &[] as &[String]);

        let mut routes = RouteSet::new();
        routes.get("/a", by_id);
        routes.get("/b/{id}", two);
        routes.get("/c/{slug}", record);
        let check = routes.check();
        let errors = check.errors();
        assert_eq!(errors.len(), 3, "{errors:#?}");
        assert!(
            errors[2].contains("`Record` reads `{id}`, which the path does not have"),
            "{errors:#?}"
        );
    }

    #[tokio::test]
    async fn a_trailing_slash_is_the_same_route() {
        let mut routes = RouteSet::new();
        routes.root(posts::new);
        routes.get("/posts", posts::index);
        routes.post("/posts", posts::create);
        routes.get("/posts/{id}", posts::show);
        routes.get("/posts/{id}/edit", posts::new);
        routes
            .get("/tags/{id}", posts::show)
            .constraint("id", r"\d+");
        routes.get(
            "/files/{*path}",
            |Path(path): Path<String>| async move { path },
        );
        routes.redirect("/old/{id}", "/posts/{id}", 301);
        let app = serve(routes).await;

        for (path, body) in [
            ("/", "new"),
            ("/posts/", "index"),
            ("/posts/1/edit/", "new"),
            ("/files/a/b", "a/b"),
            ("/files/a/b/", "a/b/"),
        ] {
            assert_eq!(call(&app, "GET", path).await.1, body, "{path}");
        }
        assert_eq!(call(&app, "POST", "/posts/").await.1, "create");
        assert!(call(&app, "GET", "/posts/1/")
            .await
            .1
            .ends_with("#show - id"));
        assert_eq!(call(&app, "GET", "/tags/1/").await.0, StatusCode::OK);
        assert_eq!(call(&app, "GET", "/tags/a/").await.0, StatusCode::NOT_FOUND);
        assert_eq!(
            call(&app, "DELETE", "/posts/").await.0,
            StatusCode::METHOD_NOT_ALLOWED
        );
        let (_, _, response) = call(&app, "GET", "/old/7/").await;
        assert_eq!(response.headers()[header::LOCATION], "/posts/7");
        // An empty segment is not a parameter.
        for path in ["/posts//", "/tags//", "/old//", "/posts/1//"] {
            assert_eq!(
                call(&app, "GET", path).await.0,
                StatusCode::NOT_FOUND,
                "{path}"
            );
        }
    }

    #[tokio::test]
    async fn a_subdomain_picks_the_route() {
        let mut routes = RouteSet::new();
        routes.scope("/", |admin| {
            admin.subdomain("Admin");
            admin.get("/", || async { "admin" });
        });
        routes.resources(crate::resources!(posts, only: [index]).subdomain("blog"));
        routes.get("/stats", || async { "stats" }).subdomain("");
        routes.get("/", || async { "home" });
        let check = routes.check();
        assert!(check.errors().is_empty(), "{:?}", check.errors());
        assert!(check.warnings().is_empty(), "{:?}", check.warnings());
        let app = serve(routes).await;

        for (host, path, status, text) in [
            ("admin.example.com", "/", 200, "admin"),
            ("ADMIN.example.com:80", "/", 200, "admin"),
            ("example.com", "/", 200, "home"),
            ("x.admin.example.com", "/", 200, "home"),
            ("blog.example.com", "/posts", 200, "index"),
            ("example.com", "/posts", 404, ""),
            ("example.com", "/stats", 200, "stats"),
            ("admin.example.com", "/stats", 404, ""),
        ] {
            let request = HttpRequest::builder().uri(path).header("host", host);
            let (answered, body, _) = call_with(&app, request).await;
            assert_eq!(answered, status, "{host}{path}");
            if status == 200 {
                assert_eq!(body, text, "{host}{path}");
            }
        }
    }

    #[tokio::test]
    async fn constraint_classes_are_ascii_as_in_ruby() {
        let mut routes = RouteSet::new();
        for (path, regex) in [
            ("/d/{v}", r"\d+"),
            ("/not_d/{v}", r"\D+"),
            ("/w/{v}", r"\w+"),
            ("/not_w/{v}", r"\W+"),
            ("/set/{v}", r"[\w.-]+"),
            ("/not_set/{v}", r"[^\d]+"),
            ("/s/{v}", r"a\sb"),
            ("/escaped/{v}", r"\\d"),
            ("/letters/{v}", r"\p{L}+"),
        ] {
            routes.get(path, posts::index).constraint("v", regex);
        }
        let app = serve(routes).await;
        // `%D9%A3` is the Arabic digit three, `%C3%A9` is `é`, `%C2%A0` a
        // no-break space, `%5C` a backslash.
        for (path, matches) in [
            ("/d/42", true),
            ("/d/%D9%A3", false),
            ("/not_d/%D9%A3", true),
            ("/not_d/4", false),
            ("/w/a_1", true),
            ("/w/%C3%A9", false),
            ("/not_w/%C3%A9", true),
            ("/not_w/a", false),
            ("/set/a-1.b", true),
            ("/set/%C3%A9", false),
            ("/not_set/%D9%A3", true),
            ("/not_set/4", false),
            ("/s/a%20b", true),
            ("/s/a%C2%A0b", false),
            ("/escaped/%5Cd", true),
            ("/escaped/4", false),
            ("/letters/%C3%A9", true),
        ] {
            let status = call(&app, "GET", path).await.0;
            assert_eq!(status == StatusCode::OK, matches, "{path} is {status}");
        }
    }

    #[test]
    fn covers_follows_specificity() {
        let p = |s: &str| Pattern::parse(s).segments().to_vec();
        assert!(covers(&p("/posts/{id}"), &p("/posts/new")));
        assert!(!covers(&p("/posts/new"), &p("/posts/{id}")));
        assert!(covers(&p("/{*all}"), &p("/a/b/{c}")));
        assert!(!covers(&p("/a/{*rest}"), &p("/a")));
        assert!(!covers(&p("/posts/{id}"), &p("/posts/{id}/edit")));
    }
}
