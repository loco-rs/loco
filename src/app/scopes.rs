//! The scopes of an app, entered by hand.

use std::sync::Arc;

use crate::{app::AppContext, clock::Clock, controller::scope::Scope};

/// What a task of the app runs in (`AppContext::db_scope`), for code polled by hand.
pub struct Scopes {
    clock: Clock,
    scope: Arc<Scope>,
    #[cfg(loco_db)]
    db: loco_orm::exec::TaskScope,
}

impl Scopes {
    #[must_use]
    pub fn of(ctx: &AppContext) -> Self {
        let scope = Scope {
            routes: Some(ctx.routes.clone()),
            context: Some(Arc::new(ctx.clone())),
            #[cfg(loco_db)]
            attachments: Some(crate::attachments::Service::of(ctx).into_arc()),
            ..Scope::here()
        };
        Self {
            clock: ctx.clock.clone(),
            scope: Arc::new(scope),
            #[cfg(loco_db)]
            db: ctx.db.__task_scope(),
        }
    }

    /// Runs `f` in the scopes.
    pub fn enter(&self, f: &mut dyn FnMut()) {
        self.clock.sync_scope(|| {
            self.scope.clone().sync_run(|| {
                #[cfg(loco_db)]
                self.db.__enter(f);
                #[cfg(not(loco_db))]
                f();
            });
        });
    }
}
