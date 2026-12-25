//! What every request runs inside of: the app's clock, `errors:` config,
//! route table and database.

use std::sync::Arc;

use axum::{extract::Request, response::Response, Router as AXRouter};
use futures_util::future::BoxFuture;

use super::{
    middleware::steps::{Next, Step, Steps},
    scope,
    scoped_body::{self, BodyScope},
};
use crate::{
    app::AppContext,
    config::Errors,
    instrumentation::{self, Observe},
};

/// Runs every request `router` serves (so far) inside a [`RequestScope`] of
/// `ctx`. Nesting is harmless: a request that is in the scope of `ctx` already
/// goes straight on.
pub fn scope_requests<S>(router: AXRouter<S>, ctx: &AppContext) -> AXRouter<S>
where
    S: Clone + Send + Sync + 'static,
{
    router.layer(Steps::one(RequestScope::of(ctx)))
}

/// Runs the request with the app's clock as the one [`crate::clock::now`]
/// reads, the app's `errors:` config as the one error responses follow, the
/// app's route table as the one [`path`](super::path) reads, its context as the
/// one a route's layers read, and the
/// app's database as the one loco-orm statements use when none is named
/// (`loco_orm::Current`).
///
/// A streaming body (`Body::from_stream`, SSE) is polled after this returns;
/// [`scoped_body::scope_body`] keeps the clock, route table and database in
/// scope for it.
pub struct RequestScope {
    observe: Observe,
    errors: Arc<Errors>,
    #[cfg(loco_db)]
    attachments: Arc<crate::attachments::Service>,
    ctx: Arc<AppContext>,
}

impl RequestScope {
    pub fn of(ctx: &AppContext) -> Self {
        Self {
            observe: Observe::new(&ctx.config, &ctx.environment, ctx.errors.clone()),
            errors: Arc::new(ctx.config.errors.clone()),
            #[cfg(loco_db)]
            attachments: Arc::new(crate::attachments::Service::of(ctx)),
            ctx: Arc::new(ctx.clone()),
        }
    }

    async fn serve(&self, req: Request, next: Next<'_>) -> Response {
        let run = || {
            let run = scope::with_errors(self.errors.clone(), next.run(req));
            scope::with_context(
                self.ctx.clone(),
                scope::with_routes(self.ctx.routes.clone(), run),
            )
        };
        // The handler's future is built inside the database scope, not moved into it.
        #[cfg(loco_db)]
        let run = self.attachments.clone().scope(self.ctx.db.scope_with(run));
        #[cfg(not(loco_db))]
        let run = run();
        let response = self.ctx.clock.scope(run).await;
        scoped_body::scope_body(response, || BodyScope {
            ctx: self.ctx.clone(),
            #[cfg(loco_db)]
            attachments: self.attachments.clone(),
        })
    }
}

impl Step for RequestScope {
    fn call<'a>(&'a self, req: Request, next: Next<'a>) -> BoxFuture<'a, Response> {
        let in_scope = instrumentation::is_serving()
            && scope::context().is_some_and(|ctx| ctx.is_same(&self.ctx));
        if in_scope {
            return next.run(req);
        }
        Box::pin(instrumentation::observe(&self.observe, req, move |req| {
            self.serve(req, next)
        }))
    }
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, middleware::from_fn, routing::get};
    use tower::ServiceExt as _;

    use super::*;

    /// Which entered scope the code runs in.
    fn entered() -> usize {
        Arc::as_ptr(&scope::context().expect("a scope")) as usize
    }

    #[tokio::test]
    async fn a_request_enters_the_scope_of_its_app_once() {
        let ctx = crate::tests_cfg::app::get_app_context().await;
        let router = AXRouter::new().route("/", get(|| async { entered().to_string() }));
        let router = scope_requests(router, &ctx).layer(from_fn(
            |req: Request, next: axum::middleware::Next| async move {
                let outer = entered().to_string();
                let inner = next.run(req).await.into_body();
                let inner = axum::body::to_bytes(inner, usize::MAX).await.unwrap();
                assert_eq!(outer, String::from_utf8_lossy(&inner));
                "same"
            },
        ));
        let router = scope_requests(router, &ctx).with_state(ctx);
        let response = router.oneshot(Request::new(Body::empty())).await.unwrap();
        assert_eq!(response.status(), 200);
    }
}
