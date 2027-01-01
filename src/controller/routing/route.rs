//! One route: verbs, path, name, what it runs, and what wraps it.

use std::{
    any::{Any, TypeId},
    borrow::Cow,
    collections::HashSet,
    convert::Infallible,
    fmt,
    future::Future,
    panic::Location,
    pin::Pin,
    sync::{Arc, LazyLock, Mutex},
};

use axum::{
    extract::Request,
    http::request::Parts,
    response::{IntoResponse, Response},
    routing::{MethodRouter, Route as AxumRoute},
    Router,
};
use tower::{Layer, Service};

use super::{pattern::Pattern, verbs::Verbs};
use crate::app::AppContext;

type BoxedResponse = Pin<Box<dyn Future<Output = Response> + Send>>;
type CallFn = Arc<dyn Fn(Request, AppContext) -> BoxedResponse + Send + Sync>;
type WrapMethod = Arc<dyn Fn(MethodRouter<AppContext>) -> MethodRouter<AppContext> + Send + Sync>;
type WrapRouter = Arc<dyn Fn(Router) -> Router + Send + Sync>;
pub type RequestPredicate = Arc<dyn Fn(&Parts) -> bool + Send + Sync>;

/// What a route runs.
#[derive(Clone)]
pub enum Endpoint {
    /// A handler function.
    Handler(HandlerTarget),
    /// A redirect to another path.
    Redirect(RedirectTarget),
    /// A nested router or tower service, served under the route's path.
    Mount(MountTarget),
}

/// What a route runs: an axum handler over [`AppContext`]. Every handler is one; the trait is
/// here for the error a function that is not a handler gets.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a route handler",
    label = "this function cannot be a route's handler",
    note = "put `#[debug_handler]` on the function: the error then points at the argument or the return type that is wrong",
    note = "the extractor that reads the body (`Json`, `Form`, `Valid<Json<..>>`, `Multipart`, `Bytes`, `String`) must be the last argument, and there can be only one",
    note = "every other argument must be an extractor, such as `State(ctx): State<AppContext>` or `Path(id): Path<i64>`",
    note = "it must be `async` and return a response, `Result<Response>`: a model is not one; build a type of `src/views/` from it and return `format::json(PostView::from(post))`"
)]
pub trait RouteHandler<T>: axum::handler::Handler<T, AppContext> {}

#[diagnostic::do_not_recommend]
impl<H, T> RouteHandler<T> for H where H: axum::handler::Handler<T, AppContext> {}

/// A handler without its type. axum compiles some sixty functions for each handler type it is
/// given; it is only ever given this one, so an app compiles none of them per handler.
#[derive(Clone)]
struct AnyHandler(CallFn);

impl axum::handler::Handler<(), AppContext> for AnyHandler {
    type Future = BoxedResponse;

    fn call(self, request: Request, ctx: AppContext) -> Self::Future {
        (self.0)(request, ctx)
    }
}

/// `future` in a box: itself when it is one already, as an `async fn` handler's is.
fn boxed<F>(future: F) -> BoxedResponse
where
    F: Future<Output = Response> + Send + 'static,
{
    let mut future = Some(future);
    let already = (&mut future as &mut dyn Any).downcast_mut::<Option<BoxedResponse>>();
    if let Some(response) = already.and_then(Option::take) {
        return response;
    }
    Box::pin(async move {
        match future {
            Some(future) => future.await,
            None => unreachable!("only a boxed future is taken, and that one was returned"),
        }
    })
}

/// A handler a route runs, known by its type.
#[derive(Clone)]
pub struct HandlerTarget {
    id: TypeId,
    type_name: &'static str,
    args: &'static str,
    handler: AnyHandler,
}

impl HandlerTarget {
    #[doc(hidden)]
    pub fn of<H, T>(handler: H) -> Self
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        Self {
            id: TypeId::of::<H>(),
            type_name: std::any::type_name::<H>(),
            args: std::any::type_name::<T>(),
            handler: AnyHandler(Arc::new(move |request, ctx| {
                boxed(handler.clone().call(request, ctx))
            })),
        }
    }

    /// The handler's type: what `path(posts::show, ..)` finds the route by.
    #[must_use]
    pub fn id(&self) -> TypeId {
        self.id
    }

    /// The handler's Rust path: `my_app::controllers::posts::show`.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        self.type_name
    }

    /// The types of the handler's arguments, as one tuple.
    pub(super) fn args(&self) -> &'static str {
        self.args
    }

    /// The axum method router that serves `verbs` with this handler.
    pub(crate) fn method_router(&self, verbs: Verbs) -> MethodRouter<AppContext> {
        let handler = self.handler.clone();
        match verbs.filter() {
            Some(filter) => axum::routing::on(filter, handler),
            None => axum::routing::any(handler),
        }
    }
}

/// A redirect: the target path, filled from the request's parameters, and
/// the status.
#[derive(Clone)]
pub struct RedirectTarget {
    to: Pattern,
    status: u16,
}

impl RedirectTarget {
    /// The target path: `/new/{id}`.
    #[must_use]
    pub fn to(&self) -> &Pattern {
        &self.to
    }

    /// The status, `301` unless the route said otherwise.
    #[must_use]
    pub fn status(&self) -> u16 {
        self.status
    }
}

/// A router or service mounted under the route's path.
#[derive(Clone)]
pub struct MountTarget {
    router: Router,
}

impl MountTarget {
    /// The mounted router (a service is mounted as a router's fallback).
    pub(crate) fn router(&self) -> &Router {
        &self.router
    }
}

/// A condition a request must meet for the route to run; when none of a
/// path's routes pass, the request falls through to 404, as in Rails.
#[derive(Clone)]
pub enum Constraint {
    /// The parameter must match the regex in full: `("id", r"\d+")`.
    Param {
        /// The parameter name.
        name: Cow<'static, str>,
        /// The regex, anchored when the routes are compiled.
        regex: Cow<'static, str>,
    },
    /// The request must be for this subdomain.
    Subdomain(Cow<'static, str>),
    /// The request must pass the predicate (Rails' request lambda).
    Request(RequestPredicate),
}

impl Constraint {
    pub(super) fn subdomain(name: impl Into<Cow<'static, str>>) -> Self {
        Self::Subdomain(name.into().to_ascii_lowercase().into())
    }
}

impl fmt::Debug for Constraint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Param { name, regex } => write!(f, "{name}: /{regex}/"),
            Self::Subdomain(name) => write!(f, "subdomain: \"{name}\""),
            Self::Request(_) => f.write_str("<request>"),
        }
    }
}

/// Middleware for one route or one scope, kept so it can wrap either a
/// method router or a mounted router.
#[derive(Clone)]
pub struct LayerFn {
    name: &'static str,
    method: WrapMethod,
    router: WrapRouter,
}

impl LayerFn {
    pub(crate) fn new<L>(layer: L) -> Self
    where
        L: Layer<AxumRoute> + Clone + Send + Sync + 'static,
        L::Service: Service<Request> + Clone + Send + Sync + 'static,
        <L::Service as Service<Request>>::Response: IntoResponse + 'static,
        <L::Service as Service<Request>>::Error: Into<Infallible> + 'static,
        <L::Service as Service<Request>>::Future: Send + 'static,
    {
        let for_router = layer.clone();
        Self {
            name: std::any::type_name::<L>(),
            method: Arc::new(move |m| m.layer(layer.clone())),
            router: Arc::new(move |r| r.layer(for_router.clone())),
        }
    }

    /// The layer's type name, as `cargo loco routes --expanded` lists it.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    pub(crate) fn wrap_method(&self, method: MethodRouter<AppContext>) -> MethodRouter<AppContext> {
        (self.method)(method)
    }

    pub(crate) fn wrap_router(&self, router: Router) -> Router {
        (self.router)(router)
    }
}

impl fmt::Debug for LayerFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

/// One route: Rails' `get "/posts/:id", to: "posts#show", as: "post"` as
/// data.
///
/// A route comes from a [`RouteSet`](super::RouteSet) drawing method, which
/// returns it so it can be named or constrained:
///
/// ```rust
/// # use loco_rs::prelude::*;
/// # use loco_rs::controller::RouteSet;
/// # async fn show() -> &'static str { "" }
/// let mut routes = RouteSet::new();
/// routes.get("/posts/{id}", show).name("post").constraint("id", r"\d+");
/// ```
#[derive(Clone)]
pub struct Route {
    verbs: Verbs,
    path: Pattern,
    name: Option<Cow<'static, str>>,
    to: Endpoint,
    controller: &'static str,
    action: &'static str,
    param: &'static str,
    constraints: Vec<Constraint>,
    defaults: Vec<(&'static str, &'static str)>,
    layers: Vec<LayerFn>,
    /// Its first layer opens it to signed-out requests.
    #[cfg(feature = "auth")]
    open: bool,
    source: &'static Location<'static>,
}

impl Route {
    /// A route that runs `handler` for `verbs` at `path`; controller and
    /// action come from the handler's module path.
    #[track_caller]
    pub(crate) fn handler<H, T>(verbs: Verbs, path: &str, handler: H) -> Self
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        Self::to_target(verbs, path, HandlerTarget::of(handler))
    }

    #[track_caller]
    fn to_target(verbs: Verbs, path: &str, target: HandlerTarget) -> Self {
        let (controller, action) = controller_action(target.type_name);
        Self::new(verbs, path, Endpoint::Handler(target), controller, action)
    }

    #[track_caller]
    pub(crate) fn redirect(path: &str, to: &str, status: u16) -> Self {
        let target = RedirectTarget {
            to: Pattern::parse(to),
            status,
        };
        Self::new(Verbs::GET, path, Endpoint::Redirect(target), "", "")
    }

    #[track_caller]
    pub(crate) fn mount(path: &str, router: Router) -> Self {
        Self::new(
            Verbs::ANY,
            path,
            Endpoint::Mount(MountTarget { router }),
            "",
            "",
        )
    }

    #[track_caller]
    fn new(
        verbs: Verbs,
        path: &str,
        to: Endpoint,
        controller: &'static str,
        action: &'static str,
    ) -> Self {
        Self {
            verbs,
            path: Pattern::parse(path),
            name: None,
            to,
            controller,
            action,
            param: "id",
            constraints: Vec::new(),
            defaults: Vec::new(),
            layers: Vec::new(),
            #[cfg(feature = "auth")]
            open: false,
            source: Location::caller(),
        }
    }

    // ---- reading ----

    /// The verbs it answers.
    #[must_use]
    pub fn verbs(&self) -> Verbs {
        self.verbs
    }

    /// The full path, scopes included: `/api/posts/{id}`.
    #[must_use]
    pub fn path(&self) -> &Pattern {
        &self.path
    }

    /// The name, scope prefixes included: `api_post`. Scope prefixes are
    /// added when the scope's closure returns.
    #[must_use]
    pub fn route_name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// What the route runs.
    #[must_use]
    pub fn endpoint(&self) -> &Endpoint {
        &self.to
    }

    /// The handler's type, for a route that runs a handler.
    #[must_use]
    pub fn handler_id(&self) -> Option<TypeId> {
        match &self.to {
            Endpoint::Handler(h) => Some(h.id),
            _ => None,
        }
    }

    /// The controller path: `api/posts`. Empty for a redirect, a mount or a
    /// closure.
    #[must_use]
    pub fn controller(&self) -> &'static str {
        self.controller
    }

    /// The action: `show`. Empty for a redirect, a mount or a closure.
    #[must_use]
    pub fn action(&self) -> &'static str {
        self.action
    }

    /// The parameter that holds the record key: `id`, or what
    /// [`Route::param`] set.
    #[must_use]
    pub fn param_name(&self) -> &'static str {
        self.param
    }

    /// The constraints, the route's own and its scopes'.
    #[must_use]
    pub fn constraints(&self) -> &[Constraint] {
        &self.constraints
    }

    /// The default parameters: `[("format", "json")]`.
    #[must_use]
    pub fn default_params(&self) -> &[(&'static str, &'static str)] {
        &self.defaults
    }

    /// The middleware around this route, outermost first: scope layers,
    /// then the route's own.
    #[must_use]
    pub fn layers(&self) -> &[LayerFn] {
        &self.layers
    }

    /// Where the route was drawn: the file and line of the drawing call.
    #[must_use]
    pub fn source(&self) -> &'static Location<'static> {
        self.source
    }

    /// The route as `controller#action` (`api/posts#show`), as Rails prints
    /// it; empty when the route has no controller.
    #[must_use]
    pub fn to_action(&self) -> String {
        if self.controller.is_empty() && self.action.is_empty() {
            String::new()
        } else {
            format!("{}#{}", self.controller, self.action)
        }
    }

    // ---- drawing ----

    /// Names the route: Rails' `as:`. Inside a namespace the namespace's
    /// prefix is added when its closure returns (`post` becomes `api_post`).
    pub fn name(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        self.name = Some(name.into());
        self
    }

    /// Keys the record by `param` instead of `id`: Rails' `param: :slug`.
    pub fn param(&mut self, param: &'static str) -> &mut Self {
        self.param = param;
        self
    }

    /// Requires `param` to match `regex` in full: Rails' `constraints: { id:
    /// /\d+/ }`.
    pub fn constraint(
        &mut self,
        param: impl Into<Cow<'static, str>>,
        regex: impl Into<Cow<'static, str>>,
    ) -> &mut Self {
        self.constraints.push(Constraint::Param {
            name: param.into(),
            regex: regex.into(),
        });
        self
    }

    /// Requires the request to be for the subdomain `name`: Rails'
    /// `constraints subdomain: "admin"`. It is all of the host but its last
    /// two labels: `a.b` in `a.b.example.com`, and `""` in `example.com`. For
    /// a domain such as `example.co.uk`, use
    /// [`subdomain`](crate::controller::routing::subdomain) in a `constraint_fn`.
    pub fn subdomain(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        self.constraints.push(Constraint::subdomain(name));
        self
    }

    /// Requires the request to pass `check`: Rails' constraint lambda.
    pub fn constraint_fn<F>(&mut self, check: F) -> &mut Self
    where
        F: Fn(&Parts) -> bool + Send + Sync + 'static,
    {
        self.constraints.push(Constraint::Request(Arc::new(check)));
        self
    }

    /// Default parameters, read by [`Format`](crate::prelude::Format):
    /// Rails' `defaults: { format: :json }`.
    pub fn defaults<I>(&mut self, defaults: I) -> &mut Self
    where
        I: IntoIterator<Item = (&'static str, &'static str)>,
    {
        self.defaults.extend(defaults);
        self
    }

    /// Wraps this route alone in `layer`, inside any scope layers.
    pub fn layer<L>(&mut self, layer: L) -> &mut Self
    where
        L: Layer<AxumRoute> + Clone + Send + Sync + 'static,
        L::Service: Service<Request> + Clone + Send + Sync + 'static,
        <L::Service as Service<Request>>::Response: IntoResponse + 'static,
        <L::Service as Service<Request>>::Error: Into<Infallible> + 'static,
        <L::Service as Service<Request>>::Future: Send + 'static,
    {
        self.layers.push(LayerFn::new(layer));
        self
    }

    /// Answers `429` to the requests over `to` from one address in `within`:
    /// Rails' `rate_limit to: 10, within: 3.minutes`. For another key or
    /// answer, use [`layer`](Self::layer) with a
    /// [`RateLimit`](crate::controller::rate_limit::RateLimit).
    ///
    /// ```rust
    /// # use loco_rs::controller::RouteSet;
    /// # use std::time::Duration;
    /// # async fn create() -> &'static str { "" }
    /// # let mut routes = RouteSet::new();
    /// routes.post("/session", create).rate_limit(10, Duration::from_secs(180));
    /// ```
    pub fn rate_limit(&mut self, to: u32, within: std::time::Duration) -> &mut Self {
        self.layer(crate::controller::rate_limit::RateLimit::new(to, within))
    }

    /// Opens the route to signed-out requests, whatever scope it is in, unless
    /// the route, or a scope inside the open block, asks for a sign-in itself.
    /// The mark has to be seen by the layers around the route, so it stays the
    /// outermost one.
    #[cfg(feature = "auth")]
    pub(crate) fn allow_unauthenticated(&mut self) {
        let require = std::any::type_name::<crate::auth::RequireAuthentication>();
        let closed = |layer: &LayerFn| layer.name() == require;
        if !self.open && !self.layers.iter().any(closed) {
            self.open = true;
            let mark = axum::Extension(crate::auth::AllowUnauthenticated);
            self.layers.insert(0, LayerFn::new(mark));
        }
    }

    /// How many of `layers`, from the front, no scope may wrap.
    const fn pinned(&self) -> usize {
        #[cfg(feature = "auth")]
        if self.open {
            return 1;
        }
        0
    }

    // ---- for the set and the resource builder ----

    #[allow(dead_code)]
    pub(crate) fn set_controller(&mut self, controller: &'static str) -> &mut Self {
        self.controller = controller;
        self
    }

    #[allow(dead_code)]
    pub(crate) fn set_action(&mut self, action: &'static str) -> &mut Self {
        self.action = action;
        self
    }

    /// Runs `handler` instead, keeping path, name and the rest; controller
    /// and action follow the new handler.
    pub(crate) fn set_handler<H, T>(&mut self, handler: H)
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        let target = HandlerTarget::of(handler);
        let (controller, action) = controller_action(target.type_name);
        self.controller = controller;
        self.action = action;
        self.to = Endpoint::Handler(target);
    }

    pub(crate) fn set_path(&mut self, path: Pattern) {
        self.path = path;
    }

    /// Applies a closing scope: its name prefix, layers (outside the
    /// route's), constraints and defaults.
    pub(crate) fn apply_scope(
        &mut self,
        name: Option<&str>,
        layers: &[LayerFn],
        constraints: &[Constraint],
        defaults: &[(&'static str, &'static str)],
    ) {
        if let (Some(prefix), Some(own)) = (name, self.name.as_deref()) {
            self.name = Some(Cow::Owned(format!("{prefix}_{own}")));
        }
        if !layers.is_empty() {
            let at = self.pinned();
            self.layers.splice(at..at, layers.iter().cloned());
        }
        let mut scoped = constraints.to_vec();
        scoped.append(&mut self.constraints);
        self.constraints = scoped;
        for (key, value) in defaults {
            if !self.defaults.iter().any(|(k, _)| k == key) {
                self.defaults.push((key, value));
            }
        }
    }
}

impl fmt::Debug for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut d = f.debug_struct("Route");
        d.field("verbs", &self.verbs)
            .field("path", &self.path.as_str())
            .field("name", &self.name);
        match &self.to {
            Endpoint::Handler(h) => d.field("to", &h.type_name),
            Endpoint::Redirect(r) => d.field("redirect", &(r.status, r.to.as_str())),
            Endpoint::Mount(_) => d.field("to", &"<mount>"),
        };
        d.field("controller", &self.controller)
            .field("action", &self.action)
            .field("param", &self.param)
            .field("constraints", &self.constraints)
            .field("defaults", &self.defaults)
            .field("layers", &self.layers);
        #[cfg(feature = "auth")]
        d.field("open", &self.open);
        d.field("source", &format_args!("{}", self.source)).finish()
    }
}

/// Controller and action from a handler's type name:
/// `app::controllers::api::posts::show` is `("api/posts", "show")`. Outside
/// a `controllers` module the controller is the parent module
/// (`loco_rs::controller::monitoring::ping` is `monitoring#ping`). A closure
/// has neither.
pub fn controller_action(type_name: &'static str) -> (&'static str, &'static str) {
    let path = type_name.split('<').next().unwrap_or(type_name);
    if path.contains('{') {
        return ("", "");
    }
    let parts: Vec<&'static str> = path.split("::").collect();
    let Some((action, modules)) = parts.split_last() else {
        return ("", "");
    };
    let start = modules
        .iter()
        .rposition(|m| *m == "controllers")
        .map_or_else(|| modules.len().saturating_sub(1), |i| i + 1);
    let modules = &modules[start..];
    let controller = match modules {
        [] => "",
        [one] => one,
        many => intern(many.join("/")),
    };
    (controller, action)
}

/// A `&'static str` for `s`, allocated once per distinct value.
fn intern(s: String) -> &'static str {
    static NAMES: LazyLock<Mutex<HashSet<&'static str>>> =
        LazyLock::new(|| Mutex::new(HashSet::new()));
    let mut names = NAMES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(found) = names.get(s.as_str()) {
        return found;
    }
    let leaked: &'static str = Box::leak(s.into_boxed_str());
    names.insert(leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_handlers_own_box_is_not_boxed_again() {
        let made: BoxedResponse = Box::pin(async { "made".into_response() });
        let at = std::ptr::from_ref(&*made).cast::<()>();
        let same = boxed(made);
        assert_eq!(std::ptr::from_ref(&*same).cast::<()>(), at);
        assert_eq!(same.await.status(), 200);

        let other = boxed(std::future::ready("other".into_response()));
        assert_eq!(other.await.status(), 200);
    }

    #[test]
    fn controller_and_action_from_the_type_name() {
        assert_eq!(
            controller_action("app::controllers::api::posts::show"),
            ("api/posts", "show")
        );
        assert_eq!(
            controller_action("app::controllers::posts::index"),
            ("posts", "index")
        );
        assert_eq!(
            controller_action("loco_rs::controller::monitoring::ping"),
            ("monitoring", "ping")
        );
        assert_eq!(
            controller_action("app::routes::draw::{{closure}}"),
            ("", "")
        );
        assert_eq!(controller_action("show"), ("", "show"));
        // one allocation per distinct controller path
        let a = controller_action("x::controllers::admin::users::show").0;
        let b = controller_action("y::controllers::admin::users::edit").0;
        assert!(std::ptr::eq(a, b));
    }
}
