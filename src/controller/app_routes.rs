//! This module defines the [`AppRoutes`] struct that is responsible for
//! configuring routes in an Axum application. It allows you to define route
//! prefixes, add routes, and configure middlewares for the application.

use std::{
    fmt,
    sync::{Arc, OnceLock},
};

use axum::{
    extract::{Request, State},
    middleware::{from_fn_with_state, Next},
    response::Response,
    Router as AXRouter,
};
use regex::Regex;

use crate::{
    app::{AppContext, Hooks},
    clock::Clock,
    config::Errors,
    controller::{
        middleware::MiddlewareLayer,
        route_info,
        route_table::{self, journal, HandlerId, RouteEntry, RouteTable},
        routes::Routes,
        scope,
        scoped_body::{self, BodyScope},
    },
    Result,
};

static NORMALIZE_URL: OnceLock<Regex> = OnceLock::new();

fn get_normalize_url() -> &'static Regex {
    NORMALIZE_URL.get_or_init(|| Regex::new(r"/+").unwrap())
}

/// Represents the routes of the application.
#[derive(Clone)]
pub struct AppRoutes {
    prefix: Option<String>,
    routes: Vec<Routes>,
    /// Which handler each route runs, where known: `handler_ids[i][j]` is for
    /// `routes[i].handlers[j]`. Claimed from the route journal in
    /// [`AppRoutes::add_route`].
    handler_ids: Vec<Vec<Option<HandlerId>>>,
    /// How many of the first `routes` are built in, and give way to an app's
    /// route for the same path.
    built_in: usize,
}

/// The built-in paths an app may route itself. These came after apps could
/// already have routes there.
fn gives_way(uri: &str) -> bool {
    uri == "/up" || uri.starts_with("/_loco/")
}

/// The full path of a handler: the controller's prefix and the handler's uri,
/// joined and normalized.
fn full_uri(prefix: Option<&String>, uri: &str) -> String {
    let mut parts = prefix.map_or_else(Vec::new, |prefix| vec![prefix.as_str()]);
    parts.push(uri);
    let joined_parts = parts.join("/");

    let normalized = get_normalize_url().replace_all(&joined_parts, "/");
    let mut uri = if normalized == "/" {
        normalized.to_string()
    } else {
        normalized
            .strip_suffix('/')
            .map_or_else(|| normalized.to_string(), ToString::to_string)
    };

    if !uri.starts_with('/') {
        uri.insert(0, '/');
    }
    uri
}

#[derive(Debug)]
pub struct ListRoutes {
    pub uri: String,
    pub actions: Vec<axum::http::Method>,
    pub method: axum::routing::MethodRouter<AppContext>,
}

impl fmt::Display for ListRoutes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let actions_str = self
            .actions
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");

        write!(f, "[{}] {}", actions_str, self.uri)
    }
}

impl AppRoutes {
    /// Create a new instance with the default routes.
    #[must_use]
    pub fn with_default_routes() -> Self {
        let mut routes = Self::empty().add_routes(vec![
            super::monitoring::routes(),
            super::jobs_dashboard::routes(),
        ]);
        routes.built_in = routes.routes.len();
        routes
    }

    /// Drops the built-in routes that `route` takes over.
    fn give_way_to(&mut self, route: &Routes) {
        for (mounted, ids) in self
            .routes
            .iter_mut()
            .zip(&mut self.handler_ids)
            .take(self.built_in)
        {
            let prefix = mounted.prefix.clone();
            let taken: Vec<bool> = mounted
                .handlers
                .iter()
                .map(|built_in| {
                    let uri = full_uri(prefix.as_ref(), &built_in.uri);
                    gives_way(&uri)
                        && route.handlers.iter().any(|handler| {
                            // No listed verbs means the route answers any.
                            full_uri(route.prefix.as_ref(), &handler.uri) == uri
                                && (handler.actions.is_empty()
                                    || handler
                                        .actions
                                        .iter()
                                        .any(|action| built_in.actions.contains(action)))
                        })
                })
                .collect();
            let mut kept = taken.iter().map(|taken| !taken);
            mounted.handlers.retain(|_| kept.next().unwrap_or(true));
            let mut kept = taken.iter().map(|taken| !taken);
            ids.retain(|_| kept.next().unwrap_or(true));
        }
    }

    /// Create an empty instance.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            prefix: None,
            routes: vec![],
            handler_ids: vec![],
            built_in: 0,
        }
    }

    #[must_use]
    pub fn collect(&self) -> Vec<ListRoutes> {
        self.get_routes()
            .iter()
            .flat_map(|controller| {
                controller.handlers.iter().map(move |handler| ListRoutes {
                    uri: full_uri(controller.prefix.as_ref(), &handler.uri),
                    actions: handler.actions.clone(),
                    method: handler.method.clone(),
                })
            })
            .collect()
    }

    /// Every routed `(method, path)` with the handler that answers it, where
    /// known: the rows of the [`RouteTable`] this app boots with.
    #[must_use]
    pub fn route_entries(&self) -> Vec<RouteEntry> {
        let mut entries = Vec::new();
        for (controller, ids) in self.routes.iter().zip(&self.handler_ids) {
            for (handler, id) in controller.handlers.iter().zip(ids) {
                let uri = full_uri(controller.prefix.as_ref(), &handler.uri);
                if handler.actions.is_empty() {
                    // `.add(uri, any(handler))`, or a method router whose
                    // verbs cannot be read: still a route, and still in the
                    // conflict check.
                    entries.push(RouteEntry::new(RouteEntry::any_method(), uri, *id));
                    continue;
                }
                for method in &handler.actions {
                    entries.push(RouteEntry::new(method.clone(), uri.clone(), *id));
                }
            }
        }
        entries
    }

    /// Get the prefix of the routes.
    #[must_use]
    pub fn get_prefix(&self) -> Option<&String> {
        self.prefix.as_ref()
    }

    /// Get the routes.
    #[must_use]
    pub fn get_routes(&self) -> &[Routes] {
        self.routes.as_ref()
    }

    /// Set a prefix for the routes. this prefix will be a prefix for all the
    /// routes.
    ///
    /// # Example
    ///
    /// In the following example you are adding api as a prefix for all routes
    ///
    /// ```rust
    /// use loco_rs::controller::AppRoutes;
    ///
    /// AppRoutes::with_default_routes().prefix("api");
    /// ```
    #[must_use]
    pub fn prefix(mut self, prefix: &str) -> Self {
        let mut prefix = prefix.to_owned();
        if !prefix.ends_with('/') {
            prefix.push('/');
        }
        if !prefix.starts_with('/') {
            prefix.insert(0, '/');
        }

        self.prefix = Some(prefix);

        self
    }

    /// Set a nested prefix for the routes. This prefix will be appended to any existing prefix.
    ///
    /// # Example
    ///
    /// In the following example, you are adding `api` as a prefix and then nesting `v1` within it:
    ///
    /// ```rust
    /// use loco_rs::controller::AppRoutes;
    /// use loco_rs::tests_cfg::*;
    ///
    /// let app_routes = AppRoutes::with_default_routes()
    ///      .prefix("api")
    ///      .add_route(controllers::auth::routes())
    ///      .nest_prefix("v1")
    ///      .add_route(controllers::home::routes());
    ///
    /// // This will result in routes like `/api/auth` and `/api/v1/home`
    /// ```
    #[must_use]
    pub fn nest_prefix(mut self, prefix: &str) -> Self {
        let prefix = self.prefix.as_ref().map_or_else(
            || prefix.to_owned(),
            |old_prefix| format!("{old_prefix}{prefix}"),
        );
        self = self.prefix(&prefix);

        self
    }

    /// Set a nested route with a prefix. This route will be added with the specified prefix.
    /// The prefix will only be applied to the routes given in this function.
    ///
    /// # Example
    ///
    /// In the following example, you are adding `api` as a prefix and then nesting a route within it:
    ///
    /// ```rust
    /// use axum::routing::get;
    /// use loco_rs::controller::{AppRoutes, Routes};
    ///
    /// let route = Routes::new().add("/notes", get(|| async { "notes" }));
    /// let app_routes = AppRoutes::with_default_routes()
    ///     .prefix("api")
    ///     .nest_route("v1", route);
    ///
    /// // This will result in routes with the prefix `/api/v1/notes`
    /// ```
    #[must_use]
    pub fn nest_route(mut self, prefix: &str, route: Routes) -> Self {
        let old_prefix = self.prefix.clone();
        self = self.nest_prefix(prefix);
        self = self.add_route(route);
        self.prefix = old_prefix;

        self
    }

    /// Set multiple nested routes with a prefix. These routes will be added with the specified prefix.
    /// The prefix will only be applied to the routes given in this function.
    ///
    /// # Example
    ///
    /// In the following example, you are adding `api` as a prefix and then nesting multiple routes within it:
    ///
    /// ```rust
    /// use axum::routing::get;
    /// use loco_rs::controller::{AppRoutes, Routes};
    ///
    /// let routes = vec![
    ///     Routes::new().add("/notes", get(|| async { "notes" })),
    ///     Routes::new().add("/users", get(|| async { "users" })),
    /// ];
    /// let app_routes = AppRoutes::with_default_routes()
    ///     .prefix("api")
    ///     .nest_routes("v1", routes);
    ///
    /// // This will result in routes with the prefix `/api/v1/notes` and `/api/v1/users`
    /// ```
    #[must_use]
    pub fn nest_routes(mut self, prefix: &str, routes: Vec<Routes>) -> Self {
        let old_prefix = self.prefix.clone();
        self = self.nest_prefix(prefix);
        self = self.add_routes(routes);
        self.prefix = old_prefix;

        self
    }

    /// Add a single route.
    #[must_use]
    pub fn add_route(mut self, mut route: Routes) -> Self {
        let routes_prefix = {
            if let Some(mut prefix) = self.prefix.clone() {
                let routes_prefix = route.prefix.clone().unwrap_or_default();

                prefix.push_str(routes_prefix.as_str());
                Some(prefix)
            } else {
                route.prefix.clone()
            }
        };

        if let Some(prefix) = routes_prefix {
            route = route.prefix(prefix.as_str());
        }

        self.give_way_to(&route);

        // The verb methods (`.get(uri, handler)`) left a note of which
        // handler each route runs; this is where it is picked up.
        self.handler_ids.push(
            route
                .handlers
                .iter()
                .map(|handler| journal::claim(&handler.uri, &handler.actions))
                .collect(),
        );
        self.routes.push(route);

        self
    }

    /// Add multiple routes.
    #[must_use]
    pub fn add_routes(mut self, mounts: Vec<Routes>) -> Self {
        for mount in mounts {
            self = self.add_route(mount);
        }

        self
    }

    #[must_use]
    pub fn middlewares<H: Hooks>(&self, ctx: &AppContext) -> Vec<Box<dyn MiddlewareLayer>> {
        H::middlewares(ctx)
            .into_iter()
            .filter(|m| m.is_enabled())
            .collect::<Vec<Box<dyn MiddlewareLayer>>>()
    }

    /// Add the routes to an existing Axum Router, and set a list of middlewares
    /// that configure in the [`crate::config::Config`]
    ///
    /// # Errors
    /// Return an [`Result`] when could not convert the router setup to
    /// [`axum::Router`].
    #[allow(clippy::cognitive_complexity)]
    pub fn to_router<H: Hooks>(
        &self,
        mut ctx: AppContext,
        mut app: AXRouter<AppContext>,
    ) -> Result<AXRouter> {
        // Every conflict in one error, before the router panics on the first.
        let entries = self.route_entries();
        let report = route_table::check(&entries);
        if !report.errors.is_empty() {
            return Err(crate::Error::Message(report.error_message()));
        }
        route_table::log_report(&report);
        // `ctx.routes` is shared by every clone of the context, so filling it
        // here fills it for the whole app. `create_context` has usually filled
        // it already, from these same routes: then it is kept, so every clone
        // keeps seeing the table the router serves. A table is filled once,
        // so a context whose table holds other routes (a test that builds a
        // second router) gets a table of its own for this one.
        if let Some(entries) = ctx.routes.fill(entries)
            && ctx.routes.entries() != entries.as_slice()
        {
            ctx.routes = RouteTable::filled(entries);
        }

        // IMPORTANT: middleware ordering in this function is opposite to what you
        // intuitively may think. when using `app.layer` to add individual middleware,
        // the LAST middleware is the FIRST to meet the outside world (a user request
        // starting), or "LIFO" order.
        // We build the "onion" from the inside (start of this function),
        // outwards (end of this function). This is why routes is first in coding order
        // here (the core of the onion), and request ID is amongst the last
        // (because every request is assigned with a unique ID, which starts its
        // "life").
        //
        // NOTE: when using ServiceBuilder#layer the order is FIRST to LAST (but we
        // don't use ServiceBuilder because it requires too complex generic typing for
        // this function). ServiceBuilder is recommended to save compile times, but that
        // may be a thing of the past as we don't notice any issues with compile times
        // using the router directly, and ServiceBuilder has been reported to give
        // issues in compile times itself (https://github.com/rust-lang/crates.io/pull/7443).
        //
        for router in self.collect() {
            tracing::info!("{}", router.to_string());
            // Each route's `RouteInfo` enters its requests here. `AppRoutes`
            // knows no controller or action for a route, so none is added.
            app = app.route(
                &router.uri,
                route_info::with_route_info(router.method, None),
            );
        }

        #[cfg(feature = "mailer")]
        {
            app = crate::mailer::preview::mount(app, &ctx);
        }

        let middlewares = self.middlewares::<H>(&ctx);
        crate::controller::middleware::take_stack_error(&ctx)?;
        for mid in middlewares {
            app = mid.apply(app)?;
            tracing::info!(name = mid.name(), "+middleware");
        }
        // Always on, and around the whole configured stack: every handler,
        // extractor and middleware (the session store writes after the
        // handler returns) reads `clock::now()` off the app's clock. Not a
        // configurable `MiddlewareLayer`, because correctness must not depend
        // on config.
        //
        // The same layer scopes the `errors:` config, which
        // `IntoResponse for Error` reads to pick the validation response,
        // and the route table `path()` reads. Boot applies it once more
        // after `after_routes`, for routes and layers added there.
        app = scope_requests(app, &ctx);
        let router = app.with_state(ctx);
        Ok(router)
    }
}

/// Runs every request `router` serves (so far) inside [`scope_request`]
/// with `ctx`'s clock, `errors:` config and route table. Nesting is harmless:
/// the innermost scope wins, and it holds the same values.
pub fn scope_requests<S>(router: AXRouter<S>, ctx: &AppContext) -> AXRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.layer(from_fn_with_state(
        RequestScope {
            clock: ctx.clock.clone(),
            errors: Arc::new(ctx.config.errors.clone()),
            routes: ctx.routes.clone(),
            #[cfg(loco_db)]
            db: ctx.db.clone(),
        },
        scope_request,
    ))
}

/// What every request runs inside of; see [`scope_request`].
#[derive(Clone)]
struct RequestScope {
    clock: Clock,
    errors: Arc<Errors>,
    routes: RouteTable,
    #[cfg(loco_db)]
    db: loco_orm::Db,
}

/// Runs the request with the app's clock as the one [`crate::clock::now`]
/// reads, the app's `errors:` config as the one error responses follow, the
/// app's route table as the one [`path`](route_table::path) reads, and the
/// app's database as the one loco-orm statements use when none is named
/// (`loco_orm::Current`).
///
/// A streaming body (`Body::from_stream`, SSE) is polled after this returns;
/// [`scoped_body::scope_body`] keeps the clock, route table and database in
/// scope for it.
async fn scope_request(State(scope): State<RequestScope>, req: Request, next: Next) -> Response {
    let errors = scope.errors;
    let run = || {
        let routes = scope.routes.clone();
        scope::with_routes(routes, scope::with_errors(errors, next.run(req)))
    };
    // The handler's future is built inside the database scope, not moved into it.
    #[cfg(loco_db)]
    let run = scope.db.scope_with(run);
    #[cfg(not(loco_db))]
    let run = run();
    let response = scope.clock.scope(run).await;
    let body_scope = BodyScope {
        clock: scope.clock,
        routes: scope.routes,
        #[cfg(loco_db)]
        db: scope.db,
    };
    scoped_body::scope_body(response, body_scope)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    #[cfg(loco_db)]
    use crate::tests_cfg;
    #[cfg(loco_db)]
    use axum::http::Method;
    use insta::assert_debug_snapshot;
    #[cfg(loco_db)]
    use rstest::rstest;
    use std::vec;
    #[cfg(loco_db)]
    use tower::ServiceExt;

    #[test]
    fn an_apps_any_route_replaces_the_built_in_one() {
        let routes = AppRoutes::with_default_routes()
            .add_route(Routes::new().add("/up", axum::routing::any(action)));
        let ups = routes
            .collect()
            .into_iter()
            .filter(|route| route.uri == "/up")
            .count();
        assert_eq!(ups, 1);
    }

    #[test]
    fn an_apps_own_up_route_replaces_the_built_in_one() {
        let routes = AppRoutes::with_default_routes()
            .add_route(Routes::new().add("/up", axum::routing::get(action)));
        let ups = routes
            .collect()
            .into_iter()
            .filter(|route| route.uri == "/up")
            .count();
        assert_eq!(ups, 1);
        assert!(route_table::check(&routes.route_entries())
            .errors
            .is_empty());
    }

    async fn action() -> Result<Response> {
        format::json("loco")
    }

    #[test]
    fn can_load_app_route_from_default() {
        let routes = AppRoutes::with_default_routes().collect();

        for route in routes {
            assert_debug_snapshot!(
                format!("[{}]", route.uri.replace('/', "[slash]")),
                format!("{:?} {}", route.actions, route.uri)
            );
        }
    }

    #[test]
    fn can_load_empty_app_routes() {
        assert_eq!(AppRoutes::empty().collect().len(), 0);
    }

    #[test]
    fn can_load_routes() {
        let router_without_prefix = Routes::new().add("/", get(action));
        let normalizer = Routes::new()
            .prefix("/normalizer")
            .add("no-slash", get(action))
            .add("/", post(action))
            .add("//loco///rs//", delete(action))
            .add("//////multiple-start", head(action))
            .add("multiple-end/////", trace(action));

        let app_router = AppRoutes::empty()
            .add_route(router_without_prefix)
            .add_route(normalizer)
            .add_routes(vec![
                Routes::new().add("multiple1", put(action)),
                Routes::new().add("multiple2", options(action)),
                Routes::new().add("multiple3", patch(action)),
            ]);

        for route in app_router.collect() {
            assert_debug_snapshot!(
                format!("[{}]", route.uri.replace('/', "[slash]")),
                format!("{:?} {}", route.actions, route.uri)
            );
        }
    }

    #[test]
    fn can_load_routes_with_root_prefix() {
        let router_without_prefix = Routes::new()
            .add("/loco", get(action))
            .add("loco-rs", get(action));

        let app_router = AppRoutes::empty()
            .prefix("api")
            .add_route(router_without_prefix);

        for route in app_router.collect() {
            assert_debug_snapshot!(
                format!("[{}]", route.uri.replace('/', "[slash]")),
                format!("{:?} {}", route.actions, route.uri)
            );
        }
    }

    #[test]
    fn can_nest_prefix() {
        let app_router = AppRoutes::empty().prefix("api").nest_prefix("v1");

        assert_eq!(app_router.get_prefix().unwrap(), "/api/v1/");
    }

    #[test]
    fn can_nest_route() {
        let route = Routes::new().add("/notes", get(action));
        let app_router = AppRoutes::empty().prefix("api").nest_route("v1", route);

        let routes = app_router.collect();
        assert_eq!(routes.len(), 1);
        assert_eq!(routes[0].uri, "/api/v1/notes");
    }

    #[test]
    fn can_nest_routes() {
        let routes = vec![
            Routes::new().add("/notes", get(action)),
            Routes::new().add("/users", get(action)),
        ];
        let app_router = AppRoutes::empty().prefix("api").nest_routes("v1", routes);

        for route in app_router.collect() {
            assert_debug_snapshot!(
                format!("[{}]", route.uri.replace('/', "[slash]")),
                format!("{:?} {}", route.actions, route.uri)
            );
        }
    }

    #[cfg(loco_db)]
    #[rstest]
    #[case(Method::GET, get(action))]
    #[case(Method::POST, post(action))]
    #[case(Method::DELETE, delete(action))]
    #[case(Method::HEAD, head(action))]
    #[case(Method::OPTIONS, options(action))]
    #[case(Method::PATCH, patch(action))]
    #[case(Method::POST, post(action))]
    #[case(Method::PUT, put(action))]
    #[case(Method::TRACE, trace(action))]
    #[tokio::test]
    async fn can_request_method(
        #[case] http_method: Method,
        #[case] method: axum::routing::MethodRouter<AppContext>,
    ) {
        let router_without_prefix = Routes::new().add("/loco", method);

        let app_router = AppRoutes::empty().add_route(router_without_prefix);

        let ctx = tests_cfg::app::get_app_context().await;
        let router = app_router
            .to_router::<tests_cfg::db::AppHook>(ctx, axum::Router::new())
            .unwrap();

        let req = axum::http::Request::builder()
            .uri("/loco")
            .method(http_method)
            .body(axum::body::Body::empty())
            .unwrap();

        let response = router.oneshot(req).await.unwrap();
        assert!(response.status().is_success());
    }
}
