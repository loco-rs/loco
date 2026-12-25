//! Middleware a request borrows instead of cloning.
//!
//! `Router::layer` puts a service around each route, and axum clones that
//! service, with everything inside it, for each request. Ten layers around
//! each other are cloned ten times over. [`Steps`] is one layer that holds a
//! list of [`Step`]s and the route behind one `Arc`: a request clones the
//! `Arc` and borrows the rest.
//!
//! A [`MiddlewareLayer`] with a [`step`](MiddlewareLayer::step) shares the
//! list of its neighbours. One without, such as an app's own, is applied with
//! [`apply`](MiddlewareLayer::apply) in its place between two lists, so the
//! order is that of the stack either way.

use std::{
    convert::Infallible,
    sync::Arc,
    task::{Context, Poll},
};

use axum::{
    body::{Body, Bytes, HttpBody},
    extract::Request,
    response::Response,
    routing::Route,
    BoxError, Router as AXRouter,
};
use futures_util::{
    future::{BoxFuture, Map},
    FutureExt as _,
};
use tower::{Layer, Service, ServiceExt as _};

use super::MiddlewareLayer;
use crate::{app::AppContext, Result};

/// One middleware, borrowed by the requests that pass it.
pub trait Step: Send + Sync + 'static {
    /// Answers `req`, with [`Next::run`] for what is inside this step.
    ///
    /// A step that has nothing to do with the response returns that future as
    /// it is: one of its own costs every request a box and a poll.
    fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response>;
}

/// What is inside a step: the steps after it, then the route.
#[derive(Clone, Copy)]
pub struct Next<'a> {
    steps: &'a [Box<dyn Step>],
    route: &'a Route,
}

impl<'a> Next<'a> {
    /// Runs the rest of the request.
    pub fn run(self, req: Request) -> BoxFuture<'a, Response> {
        if let Some((step, steps)) = self.steps.split_first() {
            return step.call(req, Next { steps, ..self });
        }
        let response = self.route.clone().oneshot(req);
        Box::pin(async move {
            match response.await {
                Ok(response) => response,
                Err(never) => match never {},
            }
        })
    }
}

/// So a tower layer can wrap it; see [`through`].
impl<'a> Service<Request> for Next<'a> {
    type Response = Response;
    type Error = Infallible;
    type Future = Map<BoxFuture<'a, Response>, fn(Response) -> Result<Response, Infallible>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Request) -> Self::Future {
        self.run(req).map(Ok)
    }
}

/// Answers `req` with `next` wrapped in a tower layer.
pub async fn through<'a, L, B>(layer: &L, req: Request, next: Next<'a>) -> Response
where
    L: Layer<Next<'a>> + Sync,
    L::Service: Service<Request, Response = Response<B>, Error = Infallible, Future: Send> + Send,
    B: HttpBody<Data = Bytes> + Send + 'static,
    B::Error: Into<BoxError>,
{
    match layer.layer(next).oneshot(req).await {
        Ok(response) => response.map(Body::new),
        Err(never) => match never {},
    }
}

/// The layer that runs a list of steps around each route.
#[derive(Clone)]
pub struct Steps(Arc<[Box<dyn Step>]>);

impl Steps {
    /// `steps`, outermost first.
    pub fn new(steps: Vec<Box<dyn Step>>) -> Self {
        Self(steps.into())
    }

    /// One step alone.
    pub fn one(step: impl Step) -> Self {
        Self::new(vec![Box::new(step)])
    }
}

impl Layer<Route> for Steps {
    type Service = Around;

    fn layer(&self, route: Route) -> Around {
        Around(Arc::new((self.clone(), route)))
    }
}

/// A route inside its [`Steps`].
#[derive(Clone)]
pub struct Around(Arc<(Steps, Route)>);

impl Service<Request> for Around {
    type Response = Response;
    type Error = Infallible;
    type Future = BoxFuture<'static, Result<Response, Infallible>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, req: Request) -> Self::Future {
        #[cfg(test)]
        ENTERED.with(|entered| entered.set(entered.get() + 1));
        let around = self.0.clone();
        Box::pin(async move {
            let (Steps(steps), route) = &*around;
            Ok(Next { steps, route }.run(req).await)
        })
    }
}

#[cfg(test)]
thread_local! {
    /// How many lists requests entered on this thread.
    static ENTERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Applies `layers`, innermost first, and the step `outermost` around them.
///
/// `drawn` says that every route of `app` was drawn in a
/// [`RouteSet`](crate::controller::RouteSet), whose routes run a form's method
/// themselves: a request need not be routed twice for `method_override`.
pub fn mount(
    mut app: AXRouter<AppContext>,
    layers: Vec<Box<dyn MiddlewareLayer>>,
    outermost: Option<Box<dyn Step>>,
    mut drawn: bool,
) -> Result<AXRouter<AppContext>> {
    // Innermost first, like `layers`.
    let mut steps: Vec<Box<dyn Step>> = Vec::new();
    for layer in layers.into_iter().filter(|layer| layer.is_enabled()) {
        let step = match layer.step()? {
            None if drawn => layer.step_around_drawn(),
            step => step,
        };
        if let Some(step) = step {
            steps.push(step);
        } else {
            app = around(app, std::mem::take(&mut steps));
            app = layer.apply(app)?;
            drawn &= layer.adds_no_action();
        }
        tracing::info!(name = layer.name(), "+middleware");
    }
    steps.extend(outermost);
    Ok(around(app, steps))
}

/// `app` inside `steps`, innermost first.
fn around(app: AXRouter<AppContext>, mut steps: Vec<Box<dyn Step>>) -> AXRouter<AppContext> {
    if steps.is_empty() {
        return app;
    }
    steps.reverse();
    app.layer(Steps::new(steps))
}

/// [`MiddlewareLayer::apply`] of a middleware that has a step, for a layer
/// that is applied alone.
pub fn apply(
    layer: &impl MiddlewareLayer,
    app: AXRouter<AppContext>,
) -> Result<AXRouter<AppContext>> {
    Ok(around(app, layer.step()?.into_iter().collect()))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use axum::routing::get;

    use super::*;
    use crate::{
        app::Hooks,
        boot::{build_router, BootResult, StartMode},
        config::Config,
        controller::{
            middleware::{request_id::RequestId, MiddlewareStack},
            scope_requests, RouteSet,
        },
        environment::Environment,
        tests_cfg::app::get_app_context,
        Error,
    };

    /// Counts the clones of the handler that owns it.
    struct Clones(Arc<AtomicUsize>);

    impl Clone for Clones {
        fn clone(&self) -> Self {
            self.0.fetch_add(1, Ordering::Relaxed);
            Self(self.0.clone())
        }
    }

    /// Notes the order the layers of a test ran in.
    #[derive(Clone, Default)]
    struct Order(Arc<std::sync::Mutex<Vec<&'static str>>>);

    struct Noting(&'static str, Order);

    impl Step for Noting {
        fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
            self.1 .0.lock().unwrap().push(self.0);
            next.run(req)
        }
    }

    /// The same as a step, and as an app writes it.
    struct Stepped(&'static str, Order);
    struct Applied(&'static str, Order);

    impl MiddlewareLayer for Stepped {
        fn name(&self) -> &'static str {
            self.0
        }
        fn config(&self) -> serde_json::Result<serde_json::Value> {
            Ok(serde_json::Value::Null)
        }
        fn step(&self) -> Result<Option<Box<dyn Step>>> {
            Ok(Some(Box::new(Noting(self.0, self.1.clone()))))
        }
        fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
            apply(self, app)
        }
    }

    impl MiddlewareLayer for Applied {
        fn name(&self) -> &'static str {
            self.0
        }
        fn config(&self) -> serde_json::Result<serde_json::Value> {
            Ok(serde_json::Value::Null)
        }
        fn apply(&self, app: AXRouter<AppContext>) -> Result<AXRouter<AppContext>> {
            let (name, order) = (self.0, self.1.clone());
            Ok(app.layer(axum::middleware::from_fn(
                move |req: Request, next: axum::middleware::Next| {
                    order.0.lock().unwrap().push(name);
                    next.run(req)
                },
            )))
        }
    }

    #[tokio::test]
    async fn steps_and_layers_keep_their_order() {
        let order = Order::default();
        let stepped = |name| Box::new(Stepped(name, order.clone())) as Box<dyn MiddlewareLayer>;
        let applied = |name| Box::new(Applied(name, order.clone())) as Box<dyn MiddlewareLayer>;
        let innermost_first = vec![
            stepped("6"),
            stepped("5"),
            applied("4"),
            applied("3"),
            stepped("2"),
            stepped("1"),
        ];
        let app = AXRouter::new().route("/", get(|| async { "ok" }));
        let app = mount(
            app,
            innermost_first,
            Some(Box::new(Noting("0", order.clone()))),
            true,
        )
        .unwrap()
        .with_state(get_app_context().await);
        let response = app.oneshot(Request::new(Body::empty())).await.unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(
            *order.0.lock().unwrap(),
            ["0", "1", "2", "3", "4", "5", "6"]
        );
        // One around the layers of the app, one inside them.
        assert_eq!(ENTERED.with(std::cell::Cell::get), 2);
    }

    /// No middleware, and the default stack.
    struct Bare;
    struct Full;

    macro_rules! hooks {
        ($app:ty, $stack:ident => $edit:expr) => {
            impl Hooks for $app {
                fn app_name() -> &'static str {
                    "steps"
                }
                async fn boot(_: StartMode, _: &Environment, _: Config) -> Result<BootResult> {
                    Err(Error::Message("not booted".to_string()))
                }
                fn routes(_: &mut RouteSet) {}
                fn middleware($stack: &mut MiddlewareStack) {
                    $edit
                }
            }
        };
    }
    hooks!(Bare, stack => *stack = MiddlewareStack::new());
    hooks!(Full, _stack => {});

    async fn clones_per_request<H: Hooks>() -> usize {
        let count = Arc::new(AtomicUsize::new(0));
        let mut ctx = get_app_context().await;
        ctx.config.server.middlewares.timeout_request =
            serde_json::from_str(r#"{"enable": true}"#).unwrap();
        ctx.config.server.middlewares.compression =
            serde_json::from_str(r#"{"enable": true}"#).unwrap();
        let held = Clones(count.clone());
        let handler = get(move || {
            let _held = &held;
            async { "ok" }
        });
        let app = AXRouter::new().route("/", handler);
        let router = build_router::<H>(RouteSet::new(), ctx.clone(), app).unwrap();
        // As boot does, around what the `after_routes` hooks added.
        let mut router = scope_requests(router, &ctx);
        let send = |router: &mut AXRouter| {
            let req = Request::builder().header("host", "localhost");
            Service::<Request>::call(router, req.body(Body::empty()).unwrap())
        };
        assert_eq!(send(&mut router).await.unwrap().status(), 200);
        let before = count.load(Ordering::Relaxed);
        assert_eq!(send(&mut router).await.unwrap().status(), 200);
        count.load(Ordering::Relaxed) - before
    }

    #[tokio::test]
    async fn the_middleware_adds_no_clone_of_what_it_wraps() {
        assert_eq!(
            clones_per_request::<Full>().await,
            clones_per_request::<Bare>().await,
        );
    }

    #[tokio::test]
    async fn a_step_applied_alone_is_the_same_middleware() {
        let app = AXRouter::new().route("/", get(|| async { "ok" }));
        let app = RequestId { enable: true }
            .apply(app)
            .unwrap()
            .with_state(get_app_context().await);
        let response = app.oneshot(Request::new(Body::empty())).await.unwrap();
        assert!(response.headers().contains_key("x-request-id"));
    }
}
