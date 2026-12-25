//! [`spawn`]: `tokio::spawn` that keeps the caller's database, clock and app.

use std::{future::Future, pin::Pin, sync::Arc};

use futures_util::future::Either;

use crate::{
    app::AppContext,
    bgworker::execution,
    clock::Clock,
    controller::{routing::RouteTable, scope},
};

/// Spawns a task that runs on the caller's database and clock.
///
/// Use it in app code in place of [`tokio::spawn`]. A tokio task does not
/// inherit the caller's task-local state, so a future spawned with
/// `tokio::spawn` from a request, job or task loses the app's database scope
/// (its ORM calls fail with "no database in scope", which is logged and sent
/// to `ctx.errors` when nobody awaits the task) and the request's clock
/// (a test's `travel_to` does not reach it). `spawn` takes the database the
/// caller's ORM calls run on ([`loco_orm::Current::db`]), the clock
/// [`crate::clock::now`] reads and the app
/// [`AppContext::current`](crate::app::AppContext::current) gives, and runs the
/// future inside them.
///
/// Inside a `transaction(..)` block the task gets the pool behind the
/// transaction, not the transaction itself: it runs on its own connection and
/// does not see the block's uncommitted writes. Outside any scope, it is plain
/// `tokio::spawn`, and the task's statements need `.on(&db)`.
///
/// In a transactional test there is one connection, and the task uses it like
/// everything else in the test: it sees the test's rows, and what it writes is
/// rolled back with them. While a transaction is open the task waits for it to
/// end, so a transaction that waits for the task fails after 5 seconds. A task
/// that is still running when the test ends writes nothing more: its next
/// statement is an error. Await its handle for its writes to count.
///
/// ```rust,ignore
/// loco_rs::spawn(async move {
///     // runs on the spawning handler's database
///     let post = Post::find(id).await?;
///     notify(&post).await
/// });
/// ```
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    // Each scope would hold a copy of it on the stack of the worker.
    let fut = Box::pin(fut);
    let request_id = execution::request_id();
    let scopes = Scopes::here();
    // Boxed: tokio's own code for a task is then built per output, not per future.
    let task: Pin<Box<dyn Future<Output = F::Output> + Send>> = Box::pin(async move {
        let mut output = None;
        let run = Box::pin(async { output = Some(fut.await) });
        scopes.run_boxed(request_id, run).await;
        output.expect("the future has ended")
    });
    tokio::spawn(task)
}

/// The clock, database, attachments and app that code runs with.
pub struct Scopes {
    clock: Option<Clock>,
    #[cfg(loco_db)]
    db: Option<loco_orm::Db>,
    #[cfg(loco_db)]
    attachments: Option<Arc<crate::attachments::Service>>,
    app: Option<Arc<AppContext>>,
    /// Only of an app's own scopes: the code running now does not pass it on.
    routes: Option<RouteTable>,
}

impl Scopes {
    /// Those of the code running now.
    pub fn here() -> Self {
        Self {
            clock: crate::clock::current(),
            #[cfg(loco_db)]
            db: loco_orm::Current::db(),
            #[cfg(loco_db)]
            attachments: crate::attachments::scoped(),
            app: scope::context(),
            routes: None,
        }
    }

    /// Those of a job of `ctx` that was queued in these: the same ones if they
    /// are on `ctx`'s database, and else `ctx`'s own (as
    /// [`AppContext::job_scope`]).
    pub fn of_job(mut self, ctx: &AppContext) -> Self {
        #[cfg(loco_db)]
        let kept = self
            .db
            .as_ref()
            .is_some_and(|db| crate::db::own::runs_in(db, &ctx.db));
        #[cfg(not(loco_db))]
        let kept = false;
        if !self.app.as_ref().is_some_and(|app| app.is_same(ctx)) {
            self.app = Some(Arc::new(ctx.clone()));
        }
        if kept {
            return self;
        }
        Self {
            clock: Some(ctx.clock.clone()),
            #[cfg(loco_db)]
            db: Some(ctx.db.clone()),
            #[cfg(loco_db)]
            attachments: Some(crate::attachments::Service::of(ctx).into_arc()),
            app: self.app,
            routes: Some(ctx.routes.clone()),
        }
    }

    /// [`run`](Self::run) without the type of the future, so an app compiles
    /// none of the scopes.
    fn run_boxed<'a>(
        self,
        request_id: Option<Arc<str>>,
        fut: Pin<Box<dyn Future<Output = ()> + Send + 'a>>,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(self.run(execution::queued_by(request_id, fut)))
    }

    /// Runs `fut` in them. Called in the task that runs it: a database's scope
    /// joins the transaction that is open where it is made.
    pub fn run<F: Future>(self, fut: F) -> impl Future<Output = F::Output> + use<F> {
        let Self {
            clock,
            #[cfg(loco_db)]
            db,
            #[cfg(loco_db)]
            attachments,
            app,
            routes,
        } = self;
        // No `async` block: it would hold what is inside the scopes twice.
        #[cfg(loco_db)]
        let run = match &db {
            Some(db) => Either::Left(db.scope(fut)),
            None => Either::Right(fut),
        };
        #[cfg(loco_db)]
        let run = match attachments {
            Some(service) => Either::Left(service.scope(run)),
            None => Either::Right(run),
        };
        #[cfg(not(loco_db))]
        let run = fut;
        let run = match app {
            Some(app) => Either::Left(scope::with_context(app, run)),
            None => Either::Right(run),
        };
        let run = match routes {
            Some(routes) => Either::Left(scope::with_routes(routes, run)),
            None => Either::Right(run),
        };
        match clock {
            Some(clock) => Either::Left(clock.scope(run)),
            None => Either::Right(run),
        }
    }
}

/// Puts a future back in the context [`context`] was called in.
#[cfg(loco_db)]
type Carrier = Box<dyn FnOnce(Work) -> Work + Send>;
#[cfg(loco_db)]
type Work = Pin<Box<dyn Future<Output = ()> + Send>>;

/// The clock, attachments, route table, app and request of the code running now, for the
/// callbacks of a transaction whose code is being dropped
/// ([`Db::on_callback_error`](loco_orm::Db::on_callback_error)). The ORM carries its own scope.
#[cfg(loco_db)]
pub fn context() -> Carrier {
    use crate::{controller::scope, instrumentation};

    let clock = crate::clock::current();
    let attachments = crate::attachments::scoped();
    let routes = scope::routes();
    let app = scope::context();
    let errors = scope::errors();
    let request = instrumentation::current();
    let tag = instrumentation::sql::current_tag();
    let request_id = execution::request_id();
    Box::new(move |mut work| {
        work = Box::pin(execution::queued_by(request_id, work));
        if let Some(tag) = tag {
            work = Box::pin(instrumentation::sql::tagged(tag, work));
        }
        if let Some(request) = request {
            work = Box::pin(request.scope(work));
        }
        if let Some(errors) = errors {
            work = Box::pin(scope::with_errors(errors, work));
        }
        if let Some(app) = app {
            work = Box::pin(scope::with_context(app, work));
        }
        if let Some(routes) = routes {
            work = Box::pin(scope::with_routes(routes, work));
        }
        if let Some(service) = attachments {
            work = Box::pin(service.scope(work));
        }
        if let Some(clock) = clock {
            work = Box::pin(async move { clock.scope(work).await });
        }
        work
    })
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};

    use crate::clock::{self, Clock};

    #[tokio::test]
    async fn spawn_runs_on_the_spawning_clock() {
        let at = Utc.with_ymd_and_hms(2001, 2, 3, 4, 5, 6).unwrap();
        let clock = Clock::default();
        clock.travel_to(at);
        let (spawned, bare) = clock
            .scope(async {
                let spawned = super::spawn(async { clock::now() }).await.expect("join");
                let bare = tokio::spawn(async { clock::now() }).await.expect("join");
                (spawned, bare)
            })
            .await;
        assert_eq!(spawned, at, "loco_rs::spawn keeps the travelled clock");
        assert_ne!(bare, at, "a bare tokio::spawn reads the wall clock");
    }

    /// A job that updates one row is a future of 24 KB in a debug build. The
    /// scopes around it may not each copy it: a worker has 2 MB of stack.
    #[test]
    fn spawn_needs_little_stack_for_a_large_future() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_stack_size(512 * 1024)
            .enable_all()
            .build()
            .unwrap();
        let sum = runtime.block_on(async {
            Clock::default()
                .scope(async {
                    super::spawn(async {
                        let row = std::hint::black_box([1_u8; 24 * 1024]);
                        tokio::task::yield_now().await;
                        row.iter().map(|b| usize::from(*b)).sum::<usize>()
                    })
                    .await
                    .expect("join")
                })
                .await
        });
        assert_eq!(sum, 24 * 1024);
    }
}
