//! A test's body in the scopes of its app.
//!
//! A test crate has one body per test, and `LocalKey::scope` compiles code of
//! its own for each future it is given. So the scopes here are entered at each
//! poll, by code that does not depend on the body.

use std::{
    future::Future,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use crate::app::AppContext;

/// What a task of the app runs in (`AppContext::db_scope`), for code polled by hand.
struct Scopes {
    ctx: Arc<AppContext>,
    #[cfg(loco_db)]
    attachments: Arc<crate::attachments::Service>,
    #[cfg(loco_db)]
    db: loco_orm::exec::TaskScope,
}

impl Scopes {
    fn of(ctx: &AppContext) -> Self {
        Self {
            #[cfg(loco_db)]
            attachments: crate::attachments::Service::of(ctx).into_arc(),
            #[cfg(loco_db)]
            db: ctx.db.__task_scope(),
            ctx: Arc::new(ctx.clone()),
        }
    }

    fn enter(&self, f: &mut dyn FnMut()) {
        use crate::controller::scope::{sync_with_context, sync_with_routes};

        self.ctx.clock.sync_scope(|| {
            sync_with_context(self.ctx.clone(), || {
                sync_with_routes(self.ctx.routes.clone(), || {
                    #[cfg(loco_db)]
                    self.attachments.sync_scope(|| self.db.__enter(f));
                    #[cfg(not(loco_db))]
                    f();
                });
            });
        });
    }
}

/// A future run in the scopes of an app, and dropped in them.
struct Scoped<F> {
    scopes: Scopes,
    // Boxed: a test body is one large future, and its layout counts toward the
    // test crate's `recursion_limit`.
    future: Option<Pin<Box<F>>>,
}

impl<F: Future> Future for Scoped<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        let Self { scopes, future } = &mut *self;
        let mut polled = Poll::Pending;
        scopes.enter(&mut || {
            let running = future.as_mut().expect("polled after it was done");
            polled = running.as_mut().poll(cx);
            if polled.is_ready() {
                *future = None;
            }
        });
        polled
    }
}

impl<F> Drop for Scoped<F> {
    fn drop(&mut self) {
        let Self { scopes, future } = self;
        if future.is_some() {
            scopes.enter(&mut || *future = None);
        }
    }
}

/// Runs the future `make` returns in the scopes of `ctx`. `make` builds it there.
pub fn run<F: Future, M: FnOnce() -> F>(
    ctx: &AppContext,
    make: M,
) -> impl Future<Output = F::Output> + use<F, M> {
    let mut scoped = Scoped {
        scopes: Scopes::of(ctx),
        future: None,
    };
    let mut make = Some(make);
    scoped.scopes.enter(&mut || {
        scoped.future = make.take().map(|make| Box::pin(make()));
    });
    scoped
}
