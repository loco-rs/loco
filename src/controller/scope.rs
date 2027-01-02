//! Per-request settings that code without a `ctx` reads.
//!
//! [`IntoResponse for Error`](crate::Error) has no `AppContext`, so the
//! always-on layer in [`scope_requests`](super::scope_requests)
//! runs every request with the app's `errors:` config in a task-local, the
//! same way it scopes the clock.
//!
//! They are one [`Scope`] behind one reference count: a request enters it by
//! counting once, and its future is polled in one task-local, not in one each.
//!
//! The functions that run a future in a scope are not `async`: an `async fn`
//! holds the future it is given twice, and one inside the other they double it
//! at every step, on a worker thread's 2 MB stack.

use std::{future::Future, sync::Arc};

use crate::{
    app::AppContext,
    config::{Errors, ValidationResponse},
    controller::routing::RouteTable,
};

/// What code running now finds without being handed it. Each is `None` where
/// nothing set it.
#[derive(Clone, Default)]
pub struct Scope {
    /// The config error responses are built from.
    pub errors: Option<Arc<Errors>>,
    /// The table `path()` builds URLs from.
    pub routes: Option<RouteTable>,
    /// The app the code belongs to.
    pub context: Option<Arc<AppContext>>,
    #[cfg(loco_db)]
    pub attachments: Option<Arc<crate::attachments::Service>>,
}

tokio::task_local! {
    static SCOPE: Arc<Scope>;
}

impl Scope {
    /// The scope the caller is in, to change a part of it.
    pub fn here() -> Self {
        SCOPE
            .try_with(|scope| (**scope).clone())
            .unwrap_or_default()
    }

    /// Runs `future` in this scope, and in no other.
    #[allow(clippy::future_not_send)]
    pub fn run<F: Future>(self: Arc<Self>, future: F) -> impl Future<Output = F::Output> {
        SCOPE.scope(self, future)
    }

    /// Runs `f` in this scope: the synchronous [`run`](Self::run).
    pub fn sync_run<R>(self: Arc<Self>, f: impl FnOnce() -> R) -> R {
        SCOPE.sync_scope(self, f)
    }
}

/// The scope the caller is in, as it is; `None` outside every one.
#[cfg(loco_db)]
pub fn current() -> Option<Arc<Scope>> {
    SCOPE.try_with(Clone::clone).ok()
}

/// How the request being served answers a failed validation. Outside a
/// request (a unit test calling `into_response()` directly) it is the
/// default, [`ValidationResponse::UnprocessableEntity`].
pub fn validation_response() -> ValidationResponse {
    part(|scope| {
        scope
            .errors
            .as_ref()
            .map(|errors| errors.validation_response)
    })
    .unwrap_or_default()
}

/// Runs `future` with `ctx` as the app it belongs to, and the rest as it is
/// for the caller.
#[allow(clippy::future_not_send)]
pub fn with_context<F: Future>(ctx: Arc<AppContext>, future: F) -> impl Future<Output = F::Output> {
    let scope = Scope {
        context: Some(ctx),
        ..Scope::here()
    };
    Arc::new(scope).run(future)
}

/// The app running this request, job or task; `None` outside them. A tower layer
/// on a route and a model callback have no other way to it.
pub fn context() -> Option<Arc<AppContext>> {
    part(|scope| scope.context.clone())
}

/// Whether [`context`] is `ctx`.
pub fn is_in(ctx: &AppContext) -> bool {
    part(|scope| scope.context.as_ref().map(|here| here.is_same(ctx))).unwrap_or(false)
}

/// The route table of the request being served; `None` outside a request.
pub fn routes() -> Option<RouteTable> {
    part(|scope| scope.routes.clone())
}

/// What stores the files of the app running; `None` outside every one.
#[cfg(loco_db)]
pub fn attachments() -> Option<Arc<crate::attachments::Service>> {
    part(|scope| scope.attachments.clone())
}

fn part<T>(of: impl FnOnce(&Scope) -> Option<T>) -> Option<T> {
    SCOPE.try_with(|scope| of(scope)).ok().flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests_cfg::app::get_app_context;

    #[tokio::test]
    async fn another_app_in_scope_leaves_the_rest_as_it_is() {
        assert!(context().is_none() && routes().is_none());
        assert_eq!(validation_response(), ValidationResponse::default());

        let ctx = Arc::new(get_app_context().await);
        let other = Arc::new(get_app_context().await);
        let errors = Errors {
            validation_response: ValidationResponse::Legacy,
            ..Errors::default()
        };
        let outer = Arc::new(Scope {
            errors: Some(Arc::new(errors)),
            routes: Some(ctx.routes.clone()),
            context: Some(ctx.clone()),
            #[cfg(loco_db)]
            attachments: None,
        });
        outer
            .run(async {
                assert!(is_in(&ctx));
                with_context(other.clone(), async {
                    assert!(is_in(&other) && !is_in(&ctx));
                    assert!(routes().is_some());
                    assert_eq!(validation_response(), ValidationResponse::Legacy);
                })
                .await;
                assert!(is_in(&ctx));
            })
            .await;
        assert!(context().is_none());
    }
}
