//! What every request runs inside of: the app's clock, `errors:` config,
//! route table and database.

use std::sync::Arc;

use axum::{
    extract::{Request, State},
    middleware::{from_fn_with_state, Next},
    response::Response,
    Router as AXRouter,
};

use super::{
    routing::RouteTable,
    scope,
    scoped_body::{self, BodyScope},
};
use crate::{
    app::AppContext,
    clock::Clock,
    config::Errors,
    instrumentation::{self, Observe},
};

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
            observe: Observe::new(&ctx.config, &ctx.environment, ctx.errors.clone()),
            errors: Arc::new(ctx.config.errors.clone()),
            routes: ctx.routes.clone(),
            #[cfg(loco_db)]
            db: ctx.db.clone(),
            #[cfg(loco_db)]
            attachments: Arc::new(crate::attachments::Service::of(ctx)),
            ctx: Arc::new(ctx.clone()),
        },
        scope_request,
    ))
}

/// What every request runs inside of; see [`scope_request`].
#[derive(Clone)]
struct RequestScope {
    clock: Clock,
    observe: Observe,
    errors: Arc<Errors>,
    routes: RouteTable,
    #[cfg(loco_db)]
    db: loco_orm::Db,
    #[cfg(loco_db)]
    attachments: Arc<crate::attachments::Service>,
    ctx: Arc<AppContext>,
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
async fn scope_request(State(scope): State<RequestScope>, req: Request, next: Next) -> Response {
    let observe = scope.observe.clone();
    instrumentation::observe(observe, req, |req| serve_scoped(scope, req, next)).await
}

async fn serve_scoped(scope: RequestScope, req: Request, next: Next) -> Response {
    let errors = scope.errors;
    let run = || {
        let routes = scope.routes.clone();
        let run = scope::with_errors(errors, next.run(req));
        scope::with_context(scope.ctx.clone(), scope::with_routes(routes, run))
    };
    // The handler's future is built inside the database scope, not moved into it.
    #[cfg(loco_db)]
    let run = scope.attachments.clone().scope(scope.db.scope_with(run));
    #[cfg(not(loco_db))]
    let run = run();
    let response = scope.clock.scope(run).await;
    let body_scope = BodyScope {
        clock: scope.clock,
        routes: scope.routes,
        ctx: scope.ctx,
        #[cfg(loco_db)]
        db: scope.db,
        #[cfg(loco_db)]
        attachments: scope.attachments,
    };
    scoped_body::scope_body(response, body_scope)
}
