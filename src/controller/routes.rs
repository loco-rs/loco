use std::convert::Infallible;

use axum::{extract::Request, response::IntoResponse, routing::Route};
use tower::{Layer, Service};

use super::{
    describe,
    route_table::{journal, HandlerId},
};
use crate::app::AppContext;
#[derive(Clone, Default, Debug)]
pub struct Routes {
    pub prefix: Option<String>,
    pub handlers: Vec<Handler>,
    // pub version: Option<String>,
}

/// One route of a [`Routes`]: its path, its axum method router, and the
/// verbs it answers.
///
/// The handler's identity (what [`path`](super::path) looks routes up by)
/// is not a field here until 2.0; it travels in the
/// [route journal](super::route_table::journal), which has three limits:
///
/// - a `Handler` built as a struct literal, or whose public fields are edited
///   after a verb method (`.get(uri, handler)`) built it, has no identity, or,
///   if it lands at a reused address with the same uri and verb, the old one;
/// - a `Routes` built on another thread than the one that runs
///   `Hooks::routes` has no identity (`Hooks::routes` is sync, so this only
///   happens when you spawn a thread to build routes);
/// - at most 4096 routes can be waiting, built but not yet added to
///   `AppRoutes`; past that the oldest half lose their identity (a debug
///   build warns when it happens).
///
/// A route without identity is still served; only `path()` cannot build its
/// URL, and says so.
#[derive(Default, Debug)]
pub struct Handler {
    pub uri: String,
    pub method: axum::routing::MethodRouter<AppContext>,
    pub actions: Vec<axum::http::Method>,
}

// Not derived: a copy of a route runs the same handler, and the route
// journal (which knows the handler by the `uri` buffer) has to hear of it.
impl Clone for Handler {
    fn clone(&self) -> Self {
        let uri = journal::owned_uri(&self.uri);
        journal::follow(&self.uri, &uri, false);
        Self {
            uri,
            method: self.method.clone(),
            actions: self.actions.clone(),
        }
    }
}

impl Routes {
    /// Creates a new [`Routes`] instance with default settings.
    #[must_use]
    #[track_caller]
    pub fn new() -> Self {
        // `doctor --wiring` learns which controller files are routed.
        crate::doctor::record_routes_file(std::panic::Location::caller().file());
        Self::default()
    }

    /// Set a prefix for the routes. this prefix will be a prefix for all the
    /// routes.
    ///
    /// # Example
    ///
    /// In the following example the we are adding `status`  as a prefix to the
    /// _ping endpoint HOST/status/_ping.
    ///
    /// ```rust
    /// use loco_rs::prelude::*;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct Health {
    ///    pub ok: bool,
    /// }
    ///
    /// async fn ping() -> Result<Response> {
    ///     format::json(Health { ok: true })
    /// }
    /// Routes::at("status").add("/_ping", get(ping));
    ///    
    /// ````
    #[must_use]
    #[track_caller]
    pub fn at(prefix: &str) -> Self {
        crate::doctor::record_routes_file(std::panic::Location::caller().file());
        Self {
            prefix: Some(prefix.to_string()),
            ..Self::default()
        }
    }

    /// Adding new router
    ///
    /// # Example
    ///
    /// This example preset how to add a get endpoint int the Router.
    ///
    /// ```rust
    /// use loco_rs::prelude::*;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct Health {
    ///    pub ok: bool,
    /// }
    ///
    /// async fn ping() -> Result<Response> {
    ///     format::json(Health { ok: true })
    /// }
    /// Routes::new().add("/_ping", get(ping));
    /// ````
    #[must_use]
    pub fn add(mut self, uri: &str, method: axum::routing::MethodRouter<AppContext>) -> Self {
        let uri = uri.to_owned();
        // The handler's type is already erased: this route has no identity,
        // and neither has anything the journal remembers at this address.
        journal::forget(&uri);
        self.handlers.push(Handler {
            uri,
            actions: describe::method_action(&method),
            method,
        });
        self
    }

    /// Push a [`Handler`] whose `actions` are recorded directly from `verb`,
    /// bypassing the [`describe::method_action`] regex entirely. This is the
    /// shared implementation behind the verb-explicit builder methods
    /// (`get`, `post`, `put`, `delete`, `patch`, `head`, `options`, `trace`).
    ///
    /// Those methods still know the handler's type, so this is also where a
    /// route gets the identity `path(handler, ..)` finds it by.
    fn add_verb(
        mut self,
        uri: &str,
        verb: axum::http::Method,
        handler: HandlerId,
        method: axum::routing::MethodRouter<AppContext>,
    ) -> Self {
        let uri = journal::owned_uri(uri);
        journal::record(&uri, &verb, handler);
        self.handlers.push(Handler {
            uri,
            actions: vec![verb],
            method,
        });
        self
    }

    /// Adding a GET route.
    ///
    /// This is a verb-explicit alternative to [`Routes::add`]: the HTTP verb
    /// is recorded directly (no regex is used to derive it).
    ///
    /// # Example
    ///
    /// ```rust
    /// use loco_rs::prelude::*;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct Health {
    ///    pub ok: bool,
    /// }
    ///
    /// async fn ping() -> Result<Response> {
    ///     format::json(Health { ok: true })
    /// }
    /// Routes::new().get("/_ping", ping);
    /// ```
    #[must_use]
    pub fn get<H, T>(self, uri: &str, handler: H) -> Self
    where
        H: axum::handler::Handler<T, AppContext>,
        T: 'static,
    {
        self.add_verb(
            uri,
            axum::http::Method::GET,
            HandlerId::of::<H>(),
            axum::routing::get(handler),
        )
    }

    /// Adding a POST route.
    ///
    /// This is a verb-explicit alternative to [`Routes::add`]: the HTTP verb
    /// is recorded directly (no regex is used to derive it).
    ///
    /// # Example
    ///
    /// ```rust
    /// use loco_rs::prelude::*;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct Health {
    ///    pub ok: bool,
    /// }
    ///
    /// async fn ping() -> Result<Response> {
    ///     format::json(Health { ok: true })
    /// }
    /// Routes::new().post("/_ping", ping);
    /// ```
    #[must_use]
    pub fn post<H, T>(self, uri: &str, handler: H) -> Self
    where
        H: axum::handler::Handler<T, AppContext>,
        T: 'static,
    {
        self.add_verb(
            uri,
            axum::http::Method::POST,
            HandlerId::of::<H>(),
            axum::routing::post(handler),
        )
    }

    /// Adding a PUT route.
    ///
    /// This is a verb-explicit alternative to [`Routes::add`]: the HTTP verb
    /// is recorded directly (no regex is used to derive it).
    #[must_use]
    pub fn put<H, T>(self, uri: &str, handler: H) -> Self
    where
        H: axum::handler::Handler<T, AppContext>,
        T: 'static,
    {
        self.add_verb(
            uri,
            axum::http::Method::PUT,
            HandlerId::of::<H>(),
            axum::routing::put(handler),
        )
    }

    /// Adding a DELETE route.
    ///
    /// This is a verb-explicit alternative to [`Routes::add`]: the HTTP verb
    /// is recorded directly (no regex is used to derive it).
    #[must_use]
    pub fn delete<H, T>(self, uri: &str, handler: H) -> Self
    where
        H: axum::handler::Handler<T, AppContext>,
        T: 'static,
    {
        self.add_verb(
            uri,
            axum::http::Method::DELETE,
            HandlerId::of::<H>(),
            axum::routing::delete(handler),
        )
    }

    /// Adding a PATCH route.
    ///
    /// This is a verb-explicit alternative to [`Routes::add`]: the HTTP verb
    /// is recorded directly (no regex is used to derive it).
    #[must_use]
    pub fn patch<H, T>(self, uri: &str, handler: H) -> Self
    where
        H: axum::handler::Handler<T, AppContext>,
        T: 'static,
    {
        self.add_verb(
            uri,
            axum::http::Method::PATCH,
            HandlerId::of::<H>(),
            axum::routing::patch(handler),
        )
    }

    /// Adding a HEAD route.
    ///
    /// This is a verb-explicit alternative to [`Routes::add`]: the HTTP verb
    /// is recorded directly (no regex is used to derive it).
    #[must_use]
    pub fn head<H, T>(self, uri: &str, handler: H) -> Self
    where
        H: axum::handler::Handler<T, AppContext>,
        T: 'static,
    {
        self.add_verb(
            uri,
            axum::http::Method::HEAD,
            HandlerId::of::<H>(),
            axum::routing::head(handler),
        )
    }

    /// Adding an OPTIONS route.
    ///
    /// This is a verb-explicit alternative to [`Routes::add`]: the HTTP verb
    /// is recorded directly (no regex is used to derive it).
    #[must_use]
    pub fn options<H, T>(self, uri: &str, handler: H) -> Self
    where
        H: axum::handler::Handler<T, AppContext>,
        T: 'static,
    {
        self.add_verb(
            uri,
            axum::http::Method::OPTIONS,
            HandlerId::of::<H>(),
            axum::routing::options(handler),
        )
    }

    /// Adding a TRACE route.
    ///
    /// This is a verb-explicit alternative to [`Routes::add`]: the HTTP verb
    /// is recorded directly (no regex is used to derive it).
    #[must_use]
    pub fn trace<H, T>(self, uri: &str, handler: H) -> Self
    where
        H: axum::handler::Handler<T, AppContext>,
        T: 'static,
    {
        self.add_verb(
            uri,
            axum::http::Method::TRACE,
            HandlerId::of::<H>(),
            axum::routing::trace(handler),
        )
    }

    /// Merge another Routes instance into this one.
    ///
    /// This method allows you to combine multiple Routes instances into a single
    /// Routes struct. All handlers from the other Routes will be added to this one.
    /// This is useful for collecting routes from different controllers before
    /// nesting them under a common prefix.
    ///
    /// # Example
    ///
    /// ```rust
    /// use loco_rs::prelude::*;
    /// use axum::routing::{get, post};
    ///
    /// async fn list_users() -> Result<Response> {
    ///     format::json("users list")
    /// }
    ///
    /// async fn create_user() -> Result<Response> {
    ///     format::json("user created")
    /// }
    ///
    /// async fn list_products() -> Result<Response> {
    ///     format::json("products list")
    /// }
    ///
    /// async fn create_product() -> Result<Response> {
    ///     format::json("product created")
    /// }
    ///
    /// // Create separate route groups
    /// let user_routes = Routes::new()
    ///     .add("/users", get(list_users))
    ///     .add("/users", post(create_user));
    ///
    /// let product_routes = Routes::new()
    ///     .add("/products", get(list_products))
    ///     .add("/products", post(create_product));
    ///
    /// // Merge them into a single Routes instance
    /// let api_routes = Routes::new()
    ///     .merge(user_routes)
    ///     .merge(product_routes);
    ///
    /// // Now nest the combined routes under /api
    /// let app_routes = Routes::new()
    ///     .add("/health", get(|| async { "ok" }))
    ///     .nest("/api", api_routes);
    ///
    /// // This will result in routes:
    /// // - GET /health
    /// // - GET /api/users
    /// // - POST /api/users
    /// // - GET /api/products
    /// // - POST /api/products
    /// ```
    #[must_use]
    pub fn merge(mut self, other: Self) -> Self {
        // Extend the handlers vector with all handlers from the other Routes
        self.handlers.extend(other.handlers);
        self
    }

    /// Merge multiple Routes instances into this one.
    ///
    /// This is a convenience method that allows you to merge multiple Routes
    /// instances at once, which is particularly useful when setting up `AppRoutes`
    /// and you want to collect routes from different controllers before nesting them.
    ///
    /// # Example
    ///
    /// ```rust
    /// use loco_rs::prelude::*;
    /// use axum::routing::{get, post};
    ///
    /// async fn list_users() -> Result<Response> {
    ///     format::json("users list")
    /// }
    ///
    /// async fn list_products() -> Result<Response> {
    ///     format::json("products list")
    /// }
    ///
    /// async fn list_orders() -> Result<Response> {
    ///     format::json("orders list")
    /// }
    ///
    /// // Create separate route groups from different controllers
    /// let user_routes = Routes::new().add("/users", get(list_users));
    /// let product_routes = Routes::new().add("/products", get(list_products));
    /// let order_routes = Routes::new().add("/orders", get(list_orders));
    ///
    /// // Merge all of them at once
    /// let api_routes = Routes::new().merge_all(vec![user_routes, product_routes, order_routes]);
    ///
    /// // Now nest the combined routes under /api
    /// let app_routes = Routes::new()
    ///     .add("/health", get(|| async { "ok" }))
    ///     .nest("/api", api_routes);
    ///
    /// // This will result in routes:
    /// // - GET /health
    /// // - GET /api/users
    /// // - GET /api/products
    /// // - GET /api/orders
    /// ```
    #[must_use]
    pub fn merge_all(mut self, others: Vec<Self>) -> Self {
        // Extend the handlers vector with all handlers from all Routes
        for other in others {
            self.handlers.extend(other.handlers);
        }
        self
    }

    /// Set a prefix for the routes. this prefix will be a prefix for all the
    /// routes.
    ///
    /// # Example
    ///
    /// In the following example the we are adding `status`  as a prefix to the
    /// _ping endpoint HOST/status/_ping.
    ///
    /// ```rust
    /// use loco_rs::prelude::*;
    /// use serde::Serialize;
    ///
    /// #[derive(Serialize)]
    /// struct Health {
    ///    pub ok: bool,
    /// }
    ///
    /// async fn ping() -> Result<Response> {
    ///     format::json(Health { ok: true })
    /// }
    /// Routes::new().prefix("status").add("/_ping", get(ping));
    /// ````
    #[must_use]
    pub fn prefix(mut self, uri: &str) -> Self {
        self.prefix = Some(uri.to_owned());
        self
    }

    /// Set a layer for the routes. this layer will be a layer for all the
    /// routes.
    ///
    /// # Example
    ///
    /// In the following example, we are adding a layer to the routes.
    ///
    /// ```rust
    /// use loco_rs::prelude::*;
    /// use tower::{Layer, Service};
    /// use tower_http::timeout::TimeoutLayer;
    /// async fn ping() -> Result<Response> {
    ///     format::json("Ok")
    /// }
    /// Routes::new().prefix("status").add("/_ping", get(ping)).layer(TimeoutLayer::new(std::time::Duration::from_secs(5)));
    /// ```
    #[allow(clippy::needless_pass_by_value)]
    #[must_use]
    pub fn layer<L>(self, layer: L) -> Self
    where
        L: Layer<Route> + Clone + Send + Sync + 'static,
        L::Service: Service<Request> + Clone + Send + Sync + 'static,
        <L::Service as Service<Request>>::Response: IntoResponse + 'static,
        <L::Service as Service<Request>>::Error: Into<Infallible> + 'static,
        <L::Service as Service<Request>>::Future: Send + 'static,
    {
        Self {
            prefix: self.prefix,
            // Moved, not cloned: the handlers stay the routes they were.
            handlers: self
                .handlers
                .into_iter()
                .map(|handler| Handler {
                    uri: handler.uri,
                    actions: handler.actions,
                    method: handler.method.layer(layer.clone()),
                })
                .collect(),
        }
    }

    /// Answers `429` to the requests over `to` from one address in `within`,
    /// on the route added last. See [`rate_limit`](crate::controller::rate_limit).
    ///
    /// # Example
    ///
    /// ```rust
    /// use std::time::Duration;
    /// use loco_rs::prelude::*;
    ///
    /// async fn new() -> Result<Response> {
    ///     format::empty()
    /// }
    /// async fn create() -> Result<Response> {
    ///     format::empty()
    /// }
    /// Routes::new()
    ///     .get("/session/new", new)
    ///     .post("/session", create)
    ///     .rate_limit(10, Duration::from_secs(180)); // `create` only
    /// ```
    #[must_use]
    pub fn rate_limit(self, to: u32, within: std::time::Duration) -> Self {
        self.rate_limit_with(crate::controller::rate_limit::RateLimit::new(to, within))
    }

    /// [`rate_limit`](Self::rate_limit) with more said about it: what to count
    /// by, or what to answer.
    #[must_use]
    pub fn rate_limit_with(mut self, limit: crate::controller::rate_limit::RateLimit) -> Self {
        if let Some(handler) = self.handlers.last_mut() {
            handler.method = std::mem::take(&mut handler.method).layer(limit);
        }
        self
    }

    /// Adds the routes `draw` adds, untouched by the layers put on the routes
    /// before them (Rails' `allow_unauthenticated_access`). Under
    /// [`AppRoutes::require_authentication`](crate::controller::AppRoutes::require_authentication)
    /// they stay closed: open them there, with its `allow_unauthenticated`.
    ///
    /// ```rust
    /// use loco_rs::{auth::RequireAuthentication, prelude::*};
    ///
    /// async fn index() -> Result<Response> {
    ///     format::empty()
    /// }
    /// Routes::new()
    ///     .get("/posts/mine", index)
    ///     .layer(RequireAuthentication)
    ///     .allow_unauthenticated(|routes| routes.get("/posts", index));
    /// ```
    #[cfg(feature = "auth")]
    #[must_use]
    pub fn allow_unauthenticated(self, draw: impl FnOnce(Self) -> Self) -> Self {
        let open = draw(Self::default()).layer(axum::Extension(crate::auth::AllowUnauthenticated));
        self.merge(open)
    }

    /// Nest another Routes instance under a prefix path.
    ///
    /// This method allows you to nest a group of routes under a specific path prefix,
    /// similar to Axum's `nest` method. The nested routes will have their URIs
    /// prefixed with the given path.
    ///
    /// # Example
    ///
    /// ```rust
    /// use loco_rs::prelude::*;
    /// use axum::routing::{get, post, delete, patch};
    ///
    /// // Define user-related handlers
    /// async fn list_users() -> Result<Response> {
    ///     format::json("users list")
    /// }
    ///
    /// async fn get_user() -> Result<Response> {
    ///     format::json("user detail")
    /// }
    ///
    /// async fn create_user() -> Result<Response> {
    ///     format::json("user created")
    /// }
    ///
    /// async fn update_user() -> Result<Response> {
    ///     format::json("user updated")
    /// }
    ///
    /// async fn delete_user() -> Result<Response> {
    ///     format::json("user deleted")
    /// }
    ///
    /// // Create API routes for users
    /// let user_routes = Routes::new()
    ///     .add("/users", get(list_users))
    ///     .add("/users", post(create_user))
    ///     .add("/users/{id}", get(get_user))
    ///     .add("/users/{id}", patch(update_user))
    ///     .add("/users/{id}", delete(delete_user));
    ///
    /// // Create the main application routes
    /// let app_routes = Routes::new()
    ///     .add("/health", get(|| async { "ok" }))
    ///     .nest("/api/v1", user_routes);
    ///
    /// // This will result in routes:
    /// // - GET /health
    /// // - GET /api/v1/users
    /// // - POST /api/v1/users
    /// // - GET /api/v1/users/{id}
    /// // - PATCH /api/v1/users/{id}
    /// // - DELETE /api/v1/users/{id}
    /// ```
    #[must_use]
    pub fn nest(mut self, path: &str, nested_routes: Self) -> Self {
        // Normalize the path to ensure it starts with / and doesn't end with /
        let mut normalized_path = path.to_string();
        if !normalized_path.starts_with('/') {
            normalized_path.insert(0, '/');
        }
        if normalized_path.ends_with('/') && normalized_path != "/" {
            normalized_path.pop();
        }

        // Process each handler from the nested routes
        for handler in nested_routes.handlers {
            // Combine the path prefix with the handler's URI
            let combined_uri = if handler.uri == "/" {
                normalized_path.clone()
            } else {
                format!("{}{}", normalized_path, handler.uri)
            };

            // Same route, new uri: its identity follows.
            journal::follow(&handler.uri, &combined_uri, true);

            // Create a new handler with the combined URI
            let new_handler = Handler {
                uri: combined_uri,
                method: handler.method,
                actions: handler.actions,
            };

            self.handlers.push(new_handler);
        }

        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use axum::routing::get;

    async fn users() -> Result<Response> {
        format::json("users list")
    }

    async fn user_detail() -> Result<Response> {
        format::json("user detail")
    }

    async fn ping() -> Result<Response> {
        format::json("pong")
    }

    #[test]
    fn test_nest_method() {
        // Create nested routes
        let api_routes = Routes::new()
            .add("/users", get(users))
            .add("/users/{id}", get(user_detail));

        // Nest them under /api
        let app_routes = Routes::new()
            .add("/ping", get(ping))
            .nest("/api", api_routes);

        // Verify the routes are correctly nested
        assert_eq!(app_routes.handlers.len(), 3);

        // Check that the ping route is unchanged
        let ping_handler = &app_routes.handlers[0];
        assert_eq!(ping_handler.uri, "/ping");

        // Check that the nested routes have the correct prefixes
        let users_handler = &app_routes.handlers[1];
        assert_eq!(users_handler.uri, "/api/users");

        let user_detail_handler = &app_routes.handlers[2];
        assert_eq!(user_detail_handler.uri, "/api/users/{id}");
    }

    #[test]
    fn test_nest_method_with_root_path() {
        // Create nested routes with a root path
        let api_routes = Routes::new()
            .add("/", get(users))
            .add("/users", get(user_detail));

        // Nest them under /api
        let app_routes = Routes::new().nest("/api", api_routes);

        // Verify the routes are correctly nested
        assert_eq!(app_routes.handlers.len(), 2);

        // Check that the root path is handled correctly
        let root_handler = &app_routes.handlers[0];
        assert_eq!(root_handler.uri, "/api");

        let users_handler = &app_routes.handlers[1];
        assert_eq!(users_handler.uri, "/api/users");
    }

    #[test]
    fn test_nest_method_with_trailing_slash() {
        // Create nested routes
        let api_routes = Routes::new().add("/users", get(users));

        // Nest them under /api/ (with trailing slash)
        let app_routes = Routes::new().nest("/api/", api_routes);

        // Verify the routes are correctly nested (trailing slash should be removed)
        assert_eq!(app_routes.handlers.len(), 1);

        let users_handler = &app_routes.handlers[0];
        assert_eq!(users_handler.uri, "/api/users");
    }

    #[test]
    fn test_nest_method_without_leading_slash() {
        // Create nested routes
        let api_routes = Routes::new().add("/users", get(users));

        // Nest them under api (without leading slash)
        let app_routes = Routes::new().nest("api", api_routes);

        // Verify the routes are correctly nested (leading slash should be added)
        assert_eq!(app_routes.handlers.len(), 1);

        let users_handler = &app_routes.handlers[0];
        assert_eq!(users_handler.uri, "/api/users");
    }

    #[test]
    fn test_merge_method() {
        // Create separate route groups
        let user_routes = Routes::new()
            .add("/users", get(users))
            .add("/users/{id}", get(user_detail));

        let product_routes = Routes::new()
            .add("/products", get(users))
            .add("/products/{id}", get(user_detail));

        // Merge them into a single Routes instance
        let merged_routes = Routes::new().merge(user_routes).merge(product_routes);

        // Verify all routes are present
        assert_eq!(merged_routes.handlers.len(), 4);

        // Check user routes
        let user_list_handler = &merged_routes.handlers[0];
        assert_eq!(user_list_handler.uri, "/users");

        let user_detail_handler = &merged_routes.handlers[1];
        assert_eq!(user_detail_handler.uri, "/users/{id}");

        // Check product routes
        let product_list_handler = &merged_routes.handlers[2];
        assert_eq!(product_list_handler.uri, "/products");

        let product_detail_handler = &merged_routes.handlers[3];
        assert_eq!(product_detail_handler.uri, "/products/{id}");
    }

    #[test]
    fn test_merge_and_nest_combination() {
        // Create separate route groups
        let user_routes = Routes::new()
            .add("/users", get(users))
            .add("/users/{id}", get(user_detail));

        let product_routes = Routes::new()
            .add("/products", get(users))
            .add("/products/{id}", get(user_detail));

        // Merge them and then nest under /api
        let api_routes = Routes::new().merge(user_routes).merge(product_routes);

        let app_routes = Routes::new()
            .add("/health", get(ping))
            .nest("/api", api_routes);

        // Verify the final structure
        assert_eq!(app_routes.handlers.len(), 5);

        // Check health route is at root level
        let health_handler = &app_routes.handlers[0];
        assert_eq!(health_handler.uri, "/health");

        // Check nested user routes
        let user_list_handler = &app_routes.handlers[1];
        assert_eq!(user_list_handler.uri, "/api/users");

        let user_detail_handler = &app_routes.handlers[2];
        assert_eq!(user_detail_handler.uri, "/api/users/{id}");

        // Check nested product routes
        let product_list_handler = &app_routes.handlers[3];
        assert_eq!(product_list_handler.uri, "/api/products");

        let product_detail_handler = &app_routes.handlers[4];
        assert_eq!(product_detail_handler.uri, "/api/products/{id}");
    }

    #[test]
    fn test_merge_all_method() {
        // Create separate route groups
        let user_routes = Routes::new().add("/users", get(users));
        let product_routes = Routes::new().add("/products", get(users));
        let order_routes = Routes::new().add("/orders", get(users));

        // Merge all of them at once
        let merged_routes =
            Routes::new().merge_all(vec![user_routes, product_routes, order_routes]);

        // Verify all routes are present
        assert_eq!(merged_routes.handlers.len(), 3);

        // Check all routes are present
        let user_handler = &merged_routes.handlers[0];
        assert_eq!(user_handler.uri, "/users");

        let product_handler = &merged_routes.handlers[1];
        assert_eq!(product_handler.uri, "/products");

        let order_handler = &merged_routes.handlers[2];
        assert_eq!(order_handler.uri, "/orders");
    }

    #[test]
    fn test_merge_all_and_nest_combination() {
        // Create separate route groups from different controllers
        let user_routes = Routes::new().add("/users", get(users));
        let product_routes = Routes::new().add("/products", get(users));
        let order_routes = Routes::new().add("/orders", get(users));

        // Merge all and then nest under /api
        let api_routes = Routes::new().merge_all(vec![user_routes, product_routes, order_routes]);

        let app_routes = Routes::new()
            .add("/health", get(ping))
            .nest("/api", api_routes);

        // Verify the final structure
        assert_eq!(app_routes.handlers.len(), 4);

        // Check health route is at root level
        let health_handler = &app_routes.handlers[0];
        assert_eq!(health_handler.uri, "/health");

        // Check nested routes
        let user_handler = &app_routes.handlers[1];
        assert_eq!(user_handler.uri, "/api/users");

        let product_handler = &app_routes.handlers[2];
        assert_eq!(product_handler.uri, "/api/products");

        let order_handler = &app_routes.handlers[3];
        assert_eq!(order_handler.uri, "/api/orders");
    }

    #[test]
    fn test_verb_explicit_get_records_action_directly() {
        // Using the new verb-explicit `get` method: this should NOT go
        // through the `describe::method_action` regex at all.
        let routes = Routes::new().get("/x", users);

        assert_eq!(routes.handlers.len(), 1);
        let handler = &routes.handlers[0];
        assert_eq!(handler.uri, "/x");
        assert_eq!(handler.actions, vec![axum::http::Method::GET]);
    }

    #[test]
    fn test_verb_explicit_distinct_paths() {
        // Distinct paths, distinct verbs: two Handler entries, exact verbs.
        let routes = Routes::new().get("/a", users).post("/b", users);

        assert_eq!(routes.handlers.len(), 2);

        let a_handler = &routes.handlers[0];
        assert_eq!(a_handler.uri, "/a");
        assert_eq!(a_handler.actions, vec![axum::http::Method::GET]);

        let b_handler = &routes.handlers[1];
        assert_eq!(b_handler.uri, "/b");
        assert_eq!(b_handler.actions, vec![axum::http::Method::POST]);
    }

    #[cfg(loco_db)]
    #[cfg(feature = "testing")]
    #[tokio::test]
    async fn test_verb_explicit_same_path_multi_verb_merges_in_router() {
        use crate::controller::app_routes::AppRoutes;
        use crate::tests_cfg;
        use tower::ServiceExt;

        // Same path, different verbs across two separate builder calls: this
        // produces TWO `Handler` entries sharing the same uri, each with a
        // single verb recorded directly (no regex involved).
        let routes = Routes::new().get("/same", users).post("/same", users);

        assert_eq!(routes.handlers.len(), 2);
        assert_eq!(routes.handlers[0].uri, "/same");
        assert_eq!(routes.handlers[0].actions, vec![axum::http::Method::GET]);
        assert_eq!(routes.handlers[1].uri, "/same");
        assert_eq!(routes.handlers[1].actions, vec![axum::http::Method::POST]);

        // Axum's `Router::route` merges method routers when called more than
        // once for the same path, as long as the verbs don't overlap (this is
        // the same mechanism that already backs `.add(uri, get(h)).add(uri,
        // post(h2))`). Verify this holds end-to-end through the real
        // `AppRoutes::to_router`, confirming both verbs are actually
        // routable (not just that construction doesn't panic).
        let app_router = AppRoutes::empty().add_route(routes);
        let ctx = tests_cfg::app::get_app_context().await;
        let router = app_router
            .to_router::<tests_cfg::db::AppHook>(ctx, axum::Router::new())
            .unwrap();

        for method in [axum::http::Method::GET, axum::http::Method::POST] {
            let req = axum::http::Request::builder()
                .uri("/same")
                .method(method.clone())
                .body(axum::body::Body::empty())
                .unwrap();
            let response = router.clone().oneshot(req).await.unwrap();
            assert!(
                response.status().is_success(),
                "expected {method} /same to succeed, got {}",
                response.status()
            );
        }
    }
}
