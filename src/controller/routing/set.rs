//! [`RouteSet`]: the app's routes as data, drawn in `Hooks::routes`.

use std::{any::TypeId, borrow::Cow, convert::Infallible};

use axum::{
    extract::Request, http::request::Parts, response::IntoResponse, routing::Route as AxumRoute,
    Router,
};
use tower::{Layer, Service};

use super::{
    compile::{self, RouteCheck},
    pattern::Pattern,
    resources::IntoResources,
    route::{Constraint, LayerFn, Route},
    verbs::Verbs,
};
use crate::{app::AppContext, environment::Environment, Error, Result};

/// One open `scope` or `namespace`: what it adds to the routes drawn inside.
#[derive(Clone)]
struct Scope {
    path: Pattern,
    name: Option<Cow<'static, str>>,
    layers: Vec<LayerFn>,
    constraints: Vec<Constraint>,
    defaults: Vec<(&'static str, &'static str)>,
    /// Index of the first route drawn inside it.
    start: usize,
}

impl Scope {
    fn new(path: Pattern, name: Option<Cow<'static, str>>, start: usize) -> Self {
        Self {
            path,
            name,
            layers: Vec::new(),
            constraints: Vec::new(),
            defaults: Vec::new(),
            start,
        }
    }
}

/// The app's routes, as Rails' `RouteSet`: every route is a value that can
/// be listed, named, replaced or removed before the server boots.
///
/// `Hooks::routes` draws into it, as `config/routes.rb` does:
///
/// ```rust
/// use loco_rs::controller::RouteSet;
/// # mod posts { pub async fn index() -> &'static str { "" } pub async fn show() -> &'static str { "" } }
/// # mod admin { pub async fn dashboard() -> &'static str { "" } }
/// # async fn home() -> &'static str { "" }
///
/// fn draw(routes: &mut RouteSet) {
///     routes.root(home);
///     routes.get("/posts", posts::index).name("posts");
///     routes.get("/posts/{id}", posts::show).name("post");
///     routes.namespace("admin", |admin| {
///         admin.get("/", admin::dashboard).name("dashboard"); // admin_dashboard
///     });
///     routes.redirect("/articles/{id}", "/posts/{id}", 301);
/// }
/// # let mut routes = RouteSet::new();
/// # draw(&mut routes);
/// # assert_eq!(routes.len(), 5);
/// ```
///
/// A scope's path applies as each route is drawn; its name prefix, layers,
/// constraints and defaults apply to every route drawn inside it when its
/// closure returns, so `admin.layer(..)` covers the whole namespace wherever
/// in the closure it is called.
#[derive(Clone)]
pub struct RouteSet {
    routes: Vec<Route>,
    scope: Vec<Scope>,
    /// Model type and the handler [`resolve`](Self::resolve) links it to.
    linked: Vec<(TypeId, TypeId)>,
}

/// The type of a value whose type has no name here.
#[cfg(loco_db)]
fn type_id_of<T: 'static>(_: T) -> TypeId {
    TypeId::of::<T>()
}

impl Default for RouteSet {
    fn default() -> Self {
        Self::new()
    }
}

impl RouteSet {
    /// An empty set.
    #[must_use]
    pub fn new() -> Self {
        Self {
            routes: Vec::new(),
            scope: vec![Scope::new(Pattern::root(), None, 0)],
            linked: Vec::new(),
        }
    }

    // ---- verbs ----

    /// `GET path` (and `HEAD`) runs `handler`: Rails' `get`.
    #[track_caller]
    pub fn get<H, T>(&mut self, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(Verbs::GET, path, handler))
    }

    /// `POST path` runs `handler`.
    #[track_caller]
    pub fn post<H, T>(&mut self, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(Verbs::POST, path, handler))
    }

    /// `PUT path` runs `handler`.
    #[track_caller]
    pub fn put<H, T>(&mut self, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(Verbs::PUT, path, handler))
    }

    /// `PATCH path` runs `handler`.
    #[track_caller]
    pub fn patch<H, T>(&mut self, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(Verbs::PATCH, path, handler))
    }

    /// `DELETE path` runs `handler`.
    #[track_caller]
    pub fn delete<H, T>(&mut self, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(Verbs::DELETE, path, handler))
    }

    /// `HEAD path` runs `handler`.
    #[track_caller]
    pub fn head<H, T>(&mut self, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(Verbs::HEAD, path, handler))
    }

    /// `OPTIONS path` runs `handler`.
    #[track_caller]
    pub fn options<H, T>(&mut self, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(Verbs::OPTIONS, path, handler))
    }

    /// Every verb at `path` runs `handler`: Rails' `match via: :all`.
    #[track_caller]
    pub fn any<H, T>(&mut self, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(Verbs::ANY, path, handler))
    }

    /// The given verbs at `path` run `handler`: Rails' `match via: [:get,
    /// :post]`.
    ///
    /// ```rust
    /// # use loco_rs::controller::RouteSet;
    /// # use axum::http::Method;
    /// # async fn search() -> &'static str { "" }
    /// let mut routes = RouteSet::new();
    /// routes.on([Method::GET, Method::POST], "/search", search);
    /// ```
    #[track_caller]
    pub fn on<H, T>(&mut self, verbs: impl Into<Verbs>, path: &str, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(verbs.into(), path, handler))
    }

    /// `GET /` runs `handler`, named `root`: Rails' `root to:`. Inside a
    /// namespace it is the namespace's root (`/admin`, `admin_root`).
    #[track_caller]
    pub fn root<H, T>(&mut self, handler: H) -> &mut Route
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        self.push(Route::handler(Verbs::GET, "/", handler))
            .name("root")
    }

    /// Links records of type `M` to the route of `handler`, so `ctx.routes.path_for(&post)`
    /// knows where a `Post` lives: Rails' `resolve("Post")`. The route itself is drawn as usual.
    ///
    /// ```rust
    /// # use loco_rs::prelude::*;
    /// # mod posts { pub async fn show() -> &'static str { "" } }
    /// # #[model(crate = loco_rs::orm)]
    /// # pub struct Post { pub id: Id<Post> }
    /// # fn main() {
    /// # let mut routes = RouteSet::new();
    /// routes.resources(resources!(posts, only: [show]));
    /// routes.resolve::<Post, _>(posts::show);
    /// # }
    /// ```
    #[cfg(loco_db)]
    pub fn resolve<M, T>(
        &mut self,
        handler: impl crate::controller::routing::RouteHandler<T>,
    ) -> &mut Self
    where
        M: 'static,
        T: 'static,
    {
        self.linked.push((TypeId::of::<M>(), type_id_of(handler)));
        self
    }

    /// `GET path` redirects to `to`, with each `{param}` of `to` filled from
    /// the request: Rails' `get "/old/:id", to: redirect("/new/%{id}")`.
    /// `status` is usually `301` (Rails' default) or `302`.
    #[track_caller]
    pub fn redirect(&mut self, path: &str, to: &str, status: u16) -> &mut Route {
        self.push(Route::redirect(path, to, status))
    }

    /// Serves `router` under `path`, every verb: Rails' `mount`. The router
    /// is outside the route table; only the mount point is listed.
    #[track_caller]
    pub fn mount(&mut self, path: &str, router: Router) -> &mut Route {
        self.push(Route::mount(path, router))
    }

    /// Serves any tower service under `path`, every verb.
    #[track_caller]
    pub fn mount_service<S>(&mut self, path: &str, service: S) -> &mut Route
    where
        S: Service<Request, Error = Infallible> + Clone + Send + Sync + 'static,
        S::Response: IntoResponse,
        S::Future: Send + 'static,
    {
        self.push(Route::mount(path, Router::new().fallback_service(service)))
    }

    // ---- scopes ----

    /// Draws `draw` under `/name`, with route names prefixed `name_`: Rails'
    /// `namespace :api`. The handlers' own module path (`api::posts`)
    /// already gives the controller (`api/posts`).
    ///
    /// ```rust
    /// # use loco_rs::prelude::*;
    /// # mod posts { pub async fn index() -> &'static str { "" } }
    /// let mut routes = RouteSet::new();
    /// routes.namespace("api", |api| api.resources(resources!(posts, only: [index])));
    /// assert_eq!(routes.find("api_posts").unwrap().path().as_str(), "/api/posts");
    /// ```
    #[track_caller]
    pub fn namespace<F>(&mut self, name: &str, draw: F)
    where
        F: FnOnce(&mut Self),
    {
        let name = name.trim_matches('/');
        let prefix = name.replace('/', "_");
        self.open(name, Some(Cow::Owned(prefix)), draw);
    }

    /// Draws `draw` under `path`, names unchanged: Rails' `scope "/path"`.
    #[track_caller]
    pub fn scope<F>(&mut self, path: &str, draw: F)
    where
        F: FnOnce(&mut Self),
    {
        self.open(path, None, draw);
    }

    fn open<F>(&mut self, path: &str, name: Option<Cow<'static, str>>, draw: F)
    where
        F: FnOnce(&mut Self),
    {
        let path = Pattern::parse(path).under(&self.current().path);
        let start = self.routes.len();
        self.scope.push(Scope::new(path, name, start));
        draw(self);
        self.close();
    }

    fn close(&mut self) {
        let Some(scope) = self.scope.pop() else {
            return;
        };
        let start = scope.start.min(self.routes.len());
        for route in &mut self.routes[start..] {
            route.apply_scope(
                scope.name.as_deref(),
                &scope.layers,
                &scope.constraints,
                &scope.defaults,
            );
        }
    }

    fn current(&self) -> &Scope {
        // the root scope is never popped outside `into_routes`
        self.scope.last().unwrap_or_else(|| unreachable!())
    }

    fn current_mut(&mut self) -> &mut Scope {
        self.scope.last_mut().unwrap_or_else(|| unreachable!())
    }

    /// Prefixes the names of the routes in the current scope with `name_`:
    /// Rails' `scope as: "name"`. Outside any scope it prefixes every route.
    pub fn name_prefix(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        let name = name.into();
        let scope = self.current_mut();
        scope.name = Some(match scope.name.take() {
            Some(outer) => Cow::Owned(format!("{outer}_{name}")),
            None => name,
        });
        self
    }

    /// Wraps every route of the current scope in `layer`: middleware for one
    /// namespace (`admin.layer(RequireUser::that(User::is_admin))`). Outside any scope it wraps
    /// every route in the set (but not routes added in `after_routes`).
    pub fn layer<L>(&mut self, layer: L) -> &mut Self
    where
        L: Layer<AxumRoute> + Clone + Send + Sync + 'static,
        L::Service: Service<Request> + Clone + Send + Sync + 'static,
        <L::Service as Service<Request>>::Response: IntoResponse + 'static,
        <L::Service as Service<Request>>::Error: Into<Infallible> + 'static,
        <L::Service as Service<Request>>::Future: Send + 'static,
    {
        self.current_mut().layers.push(LayerFn::new(layer));
        self
    }

    /// Draws `draw` with its routes open to signed-out requests, under a
    /// scope that has [`RequireAuthentication`](crate::auth::RequireAuthentication):
    /// Rails' `allow_unauthenticated_access`. A scope or a route inside `draw`
    /// that has the layer itself stays closed.
    ///
    /// ```rust
    /// # use loco_rs::{auth::RequireAuthentication, controller::RouteSet};
    /// # async fn index() -> &'static str { "" }
    /// # let mut routes = RouteSet::new();
    /// routes.scope("/", |routes| {
    ///     routes.layer(RequireAuthentication);
    ///     routes.get("/posts", index);
    ///     routes.allow_unauthenticated(|routes| {
    ///         routes.get("/session/new", index);
    ///     });
    /// });
    /// ```
    #[cfg(feature = "auth")]
    pub fn allow_unauthenticated<F>(&mut self, draw: F) -> &mut Self
    where
        F: FnOnce(&mut Self),
    {
        let start = self.routes.len();
        draw(self);
        for route in self.routes.iter_mut().skip(start) {
            route.allow_unauthenticated();
        }
        self
    }

    /// Requires every request to the current scope to be for the subdomain `name`: Rails'
    /// `constraints subdomain: "admin"`. It is all of the host but its last
    /// two labels: `a.b` in `a.b.example.com`, and `""` in `example.com`. For
    /// a domain such as `example.co.uk`, use
    /// [`subdomain`](crate::controller::routing::subdomain) in a `constraint_fn`.
    pub fn subdomain(&mut self, name: impl Into<Cow<'static, str>>) -> &mut Self {
        self.current_mut()
            .constraints
            .push(Constraint::subdomain(name));
        self
    }

    /// Requires every request to the current scope to pass `check`: Rails'
    /// `constraints(lambda) do .. end`.
    pub fn constraint_fn<F>(&mut self, check: F) -> &mut Self
    where
        F: Fn(&Parts) -> bool + Send + Sync + 'static,
    {
        self.current_mut()
            .constraints
            .push(Constraint::Request(std::sync::Arc::new(check)));
        self
    }

    /// Default parameters for every route of the current scope: Rails'
    /// `defaults format: :json do .. end`. A route's own default wins.
    pub fn defaults<I>(&mut self, defaults: I) -> &mut Self
    where
        I: IntoIterator<Item = (&'static str, &'static str)>,
    {
        self.current_mut().defaults.extend(defaults);
        self
    }

    // ---- reading and changing ----

    /// The routes, in the order they were drawn. Names inside a scope that is
    /// still open have no scope prefix yet.
    #[must_use]
    pub fn entries(&self) -> &[Route] {
        &self.routes
    }

    /// The routes, in the order they were drawn.
    pub fn iter(&self) -> std::slice::Iter<'_, Route> {
        self.routes.iter()
    }

    /// How many routes there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.routes.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    /// The route named `name` (`"api_post"`).
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Route> {
        self.routes.iter().find(|r| r.route_name() == Some(name))
    }

    /// The route named `name`, to change it.
    pub fn find_mut(&mut self, name: &str) -> Option<&mut Route> {
        self.routes
            .iter_mut()
            .find(|r| r.route_name() == Some(name))
    }

    /// Removes the route named `name` and returns it.
    ///
    /// # Errors
    ///
    /// When no route has that name: removing a route that is not there is a
    /// mistake, not a no-op.
    pub fn remove(&mut self, name: &str) -> Result<Route> {
        let index = self.index_of(name)?;
        for scope in &mut self.scope {
            if scope.start > index {
                scope.start -= 1;
            }
        }
        Ok(self.routes.remove(index))
    }

    /// Makes the route named `name` run `handler`, keeping its path, verbs,
    /// name, constraints and layers.
    ///
    /// # Errors
    ///
    /// When no route has that name.
    pub fn replace<H, T>(&mut self, name: &str, handler: H) -> Result<&mut Route>
    where
        H: crate::controller::routing::RouteHandler<T>,
        T: 'static,
    {
        let index = self.index_of(name)?;
        let route = &mut self.routes[index];
        route.set_handler(handler);
        Ok(route)
    }

    fn index_of(&self, name: &str) -> Result<usize> {
        self.routes
            .iter()
            .position(|r| r.route_name() == Some(name))
            .ok_or_else(|| {
                let mut names: Vec<&str> =
                    self.routes.iter().filter_map(Route::route_name).collect();
                names.sort_unstable();
                Error::Message(format!(
                    "no route is named `{name}`; the named routes are: {}",
                    names.join(", ")
                ))
            })
    }

    // ---- compiling ----

    /// A line for each route with a parameter its handler does not read.
    pub(crate) fn unread_parameters(&self) -> Vec<String> {
        let routes = self.clone().into_routes();
        routes.iter().filter_map(super::compile::unread).collect()
    }

    /// Runs every check the boot runs: errors (a verb and path drawn twice,
    /// paths axum refuses, duplicate names, a redirect target with params
    /// the source lacks, a constraint on a param the path lacks, a handler
    /// whose `Path` or `Record` the path cannot fill, a last parameter the
    /// handler does not read) and warnings (a route that is never reached,
    /// two that Rails would try in the other order), each with the routes' `file:line`. A
    /// `Path<Struct>` is not checked: its fields are not known here.
    #[must_use]
    pub fn check(&self) -> RouteCheck {
        compile::check(&self.clone().into_routes())
    }

    /// Checks the routes and builds the axum router that serves them, each
    /// request carrying its route's [`RouteInfo`](crate::controller::RouteInfo).
    /// The app's middleware and state are added by the caller.
    ///
    /// # Errors
    ///
    /// When any check fails; the error lists every failure.
    pub fn into_router(self, ctx: &AppContext) -> Result<Router<AppContext>> {
        compile::compile(&self.into_routes(), ctx)
    }

    // ---- for the resource builder and the compiler ----

    /// The set boot serves: the set-wide scope applied, with the framework's
    /// own routes ([`monitoring`](crate::controller::monitoring)) before the
    /// app's, except at the paths the app draws itself. The app's scope does
    /// not cover them, so a login layer on every route leaves them open. The
    /// jobs dashboard exists in development only.
    #[must_use]
    pub(crate) fn with_framework_routes(mut self, environment: &Environment) -> Self {
        let linked = std::mem::take(&mut self.linked);
        let app = self.into_routes();
        let mut framework = Self::new();
        crate::controller::monitoring::draw(&mut framework);
        if *environment == Environment::Development {
            crate::controller::jobs_dashboard::draw(&mut framework);
        }
        let mut routes = framework.into_routes();
        routes.retain(|route| !app.iter().any(|drawn| drawn.path() == route.path()));
        routes.extend(app);
        Self {
            routes,
            linked,
            ..Self::new()
        }
    }

    /// Adds `route` under the current scope's path and returns it.
    pub(crate) fn push(&mut self, mut route: Route) -> &mut Route {
        let path = route.path().under(&self.current().path);
        route.set_path(path);
        self.routes.push(route);
        let last = self.routes.len() - 1;
        &mut self.routes[last]
    }

    /// Wraps every route of the current scope in an already built layer.
    pub(crate) fn push_scope_layer(&mut self, layer: LayerFn) {
        self.current_mut().layers.push(layer);
    }

    /// The route drawn last.
    pub(crate) fn last_mut(&mut self) -> Option<&mut Route> {
        self.routes.last_mut()
    }

    /// Adds `constraint` to every route of the current scope.
    pub(crate) fn push_scope_constraint(&mut self, constraint: Constraint) {
        self.current_mut().constraints.push(constraint);
    }

    /// Draws `resources` (see [`resources!`](crate::resources)): the
    /// standard actions with Rails' paths, verbs and names, plus whatever
    /// was added to it.
    ///
    /// ```rust
    /// # use loco_rs::prelude::*;
    /// # mod posts { pub async fn index() -> &'static str { "" } pub async fn show() -> &'static str { "" } }
    /// let mut routes = RouteSet::new();
    /// routes.resources(resources!(posts, only: [index, show]));
    /// assert_eq!(routes.find("post").unwrap().path().as_str(), "/posts/{id}");
    /// ```
    #[track_caller]
    pub fn resources(&mut self, resources: impl IntoResources) {
        super::resources::draw(self, resources.into_resources());
    }

    /// Draws a singular resource (see [`resource!`](crate::resource)).
    #[track_caller]
    pub fn resource(&mut self, resource: impl IntoResources) {
        self.resources(resource);
    }

    /// The path of the scope being drawn: `/api`.
    #[allow(dead_code)]
    pub(crate) fn current_path(&self) -> &Pattern {
        &self.current().path
    }

    /// What [`resolve`](Self::resolve) linked.
    pub(crate) fn linked(&self) -> &[(TypeId, TypeId)] {
        &self.linked
    }

    /// The routes, with the set-wide name prefix, layers, constraints and
    /// defaults applied.
    pub(crate) fn into_routes(mut self) -> Vec<Route> {
        while !self.scope.is_empty() {
            self.close();
        }
        self.routes
    }
}

impl<'a> IntoIterator for &'a RouteSet {
    type Item = &'a Route;
    type IntoIter = std::slice::Iter<'a, Route>;

    fn into_iter(self) -> Self::IntoIter {
        self.routes.iter()
    }
}

impl std::fmt::Debug for RouteSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(&self.routes).finish()
    }
}
