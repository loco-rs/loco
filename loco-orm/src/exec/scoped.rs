//! The scope of the running task, set while a future is polled: what `tokio::task_local!` does,
//! with everything that does not depend on the future compiled once. Every terminal of every model is
//! awaited in one of these, and tokio's costs some 500 lines of code for each.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{ready, Context, Poll};

use super::{DynExec, TaskScope};

thread_local! {
    static HERE: RefCell<Option<TaskScope>> = const { RefCell::new(None) };
}

/// The scope a task runs in.
pub(super) struct Scopes;

#[allow(
    clippy::unused_self,
    reason = "called on a static, as `tokio::task::LocalKey` is"
)]
impl Scopes {
    /// `future` polled, and dropped, in `scope`.
    pub(super) const fn scope<F: Future>(&self, scope: TaskScope, future: F) -> Scoped<F> {
        Scoped {
            scope: Entry::Made(Some(scope)),
            future: Some(future),
        }
    }

    /// `future` in the scope `make` gives for `exec`, asked when the future is first polled: the scope around it is
    /// the one it is awaited in, which need not be the one it is built in.
    pub(super) const fn enter<F: Future>(
        &self,
        exec: Option<Arc<dyn DynExec>>,
        make: fn(Option<Arc<dyn DynExec>>) -> TaskScope,
        future: F,
    ) -> Scoped<F> {
        Scoped {
            scope: Entry::New(exec, make),
            future: Some(future),
        }
    }

    /// `f` run in `scope`.
    pub(super) fn sync_scope<R>(&self, scope: TaskScope, f: impl FnOnce() -> R) -> R {
        let mut scope = Some(scope);
        let _inside = Inside::of(&mut scope);
        f()
    }

    /// `f` of the scope now, `None` outside every one. The slot is borrowed meanwhile: `f` only reads the
    /// scope, and neither polls, enters another scope nor drops the last handle of anything.
    pub(super) fn with<R>(&self, f: impl FnOnce(&TaskScope) -> R) -> Option<R> {
        HERE.try_with(|here| here.borrow().as_ref().map(f)).ok()?
    }
}

/// The scope in the slot is the thread's until this is dropped; the slot holds the one it replaced.
struct Inside<'a>(&'a mut Option<TaskScope>);

impl<'a> Inside<'a> {
    fn of(slot: &'a mut Option<TaskScope>) -> Self {
        swap(slot);
        Self(slot)
    }
}

impl Drop for Inside<'_> {
    fn drop(&mut self) {
        swap(self.0);
    }
}

fn swap(slot: &mut Option<TaskScope>) {
    // A thread that is ending has no scope left, and runs no statement.
    let _ = HERE.try_with(|here| std::mem::swap(&mut *here.borrow_mut(), slot));
}

/// The scope of a [`Scoped`].
enum Entry {
    /// Not entered yet.
    New(
        Option<Arc<dyn DynExec>>,
        fn(Option<Arc<dyn DynExec>>) -> TaskScope,
    ),
    Made(Option<TaskScope>),
}

impl Entry {
    /// Entered until the answer is dropped.
    #[inline]
    fn inside(&mut self) -> Inside<'_> {
        if let Self::New(exec, make) = self {
            *self = Self::Made(Some(make(exec.take())));
        }
        match self {
            Self::Made(scope) => Inside::of(scope),
            Self::New(..) => finished(),
        }
    }
}

pin_project_lite::pin_project! {
    /// A future in the scope it was given ([`Scopes::scope`]).
    #[doc(hidden)]
    pub struct Scoped<F> {
        scope: Entry,
        #[pin]
        future: Option<F>,
    }

    impl<F> PinnedDrop for Scoped<F> {
        fn drop(this: Pin<&mut Self>) {
            let mut this = this.project();
            if this.future.is_some() {
                let _inside = this.scope.inside();
                this.future.set(None);
            }
        }
    }
}

impl<F: Future> Future for Scoped<F> {
    type Output = F::Output;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        let mut this = self.project();
        let Some(future) = this.future.as_mut().as_pin_mut() else {
            finished()
        };
        let _inside = this.scope.inside();
        let output = ready!(future.poll(cx));
        // Its captures are dropped in the scope too.
        this.future.set(None);
        Poll::Ready(output)
    }
}

#[cold]
#[allow(
    clippy::panic,
    reason = "a future is not polled again after its answer"
)]
fn finished() -> ! {
    panic!("a statement was polled after its answer")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, reason = "test code")]
mod tests {
    use std::future::{poll_fn, Future};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::pin::pin;
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Waker};

    use super::{Scopes, TaskScope};
    use crate::exec::{Db, Executor};

    /// A scope known by the executor in it.
    async fn scope() -> (TaskScope, usize) {
        let exec = Db::connect("sqlite::memory:").await.unwrap().__share().0;
        let id = Arc::as_ptr(&exec).cast::<()>() as usize;
        let scope = TaskScope {
            exec: Some(exec),
            ..TaskScope::default()
        };
        (scope, id)
    }

    /// The scope now, `None` outside every one.
    fn now() -> Option<usize> {
        Scopes.with(|s| Arc::as_ptr(s.exec.as_ref().unwrap()).cast::<()>() as usize)
    }

    fn poll_once<F: Future>(future: std::pin::Pin<&mut F>) -> Poll<F::Output> {
        future.poll(&mut Context::from_waker(Waker::noop()))
    }

    /// Notes the scope it is dropped in.
    struct Dropped(Arc<Mutex<Vec<Option<usize>>>>);

    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.lock().unwrap().push(now());
        }
    }

    fn noted() -> (Dropped, Arc<Mutex<Vec<Option<usize>>>>) {
        let seen = Arc::default();
        (Dropped(Arc::clone(&seen)), seen)
    }

    /// Pending once.
    async fn pause() {
        let mut paused = false;
        poll_fn(|_| {
            if std::mem::replace(&mut paused, true) {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }

    #[tokio::test]
    async fn a_scope_lasts_while_its_future_is_polled() {
        let ((outer, a), (inner, b), (sync, c)) = (scope().await, scope().await, scope().await);
        let mut future = pin!(Scopes.scope(outer, async move {
            assert_eq!(now(), Some(a));
            let nested = Scopes.scope(inner, async {
                assert_eq!(now(), Some(b));
                pause().await;
                assert_eq!(now(), Some(b));
            });
            nested.await;
            assert_eq!(now(), Some(a));
            Scopes.sync_scope(sync, || assert_eq!(now(), Some(c)));
            assert_eq!(now(), Some(a));
        }));
        assert_eq!(now(), None);
        assert!(poll_once(future.as_mut()).is_pending());
        // Between two polls the thread is in no scope, or in that of whoever polls.
        assert_eq!(now(), None);
        assert!(poll_once(future.as_mut()).is_ready());
        assert_eq!(now(), None);
    }

    #[tokio::test]
    async fn a_panic_gives_the_scope_back() {
        let ((outer, a), (inner, b)) = (scope().await, scope().await);
        let (value, seen) = noted();
        Scopes.sync_scope(outer, || {
            let mut future = Box::pin(Scopes.scope(inner, async move {
                let _value = value;
                assert_eq!(now(), Some(b));
                panic!("in the poll");
            }));
            let polled = catch_unwind(AssertUnwindSafe(|| poll_once(future.as_mut())));
            assert!(polled.is_err());
            assert_eq!(now(), Some(a));
            drop(future);
            assert_eq!(now(), Some(a));
        });
        assert_eq!(*seen.lock().unwrap(), [Some(b)]);
        assert_eq!(now(), None);
    }

    #[tokio::test]
    async fn what_a_future_holds_is_dropped_in_its_scope() {
        // Answered: with the answer, not when the future goes.
        let (first, a) = scope().await;
        let (value, seen) = noted();
        let mut future = Box::pin(Scopes.scope(first, async move { drop_later(value).await }));
        assert!(poll_once(future.as_mut()).is_ready());
        assert_eq!(*seen.lock().unwrap(), [Some(a)]);
        drop(future);
        assert_eq!(seen.lock().unwrap().len(), 1);

        // Begun or not, on a thread with no runtime.
        for polls in [0, 1] {
            let (inner, b) = scope().await;
            let (value, seen) = noted();
            let mut future = Box::pin(Scopes.scope(inner, async move {
                pause().await;
                drop(value);
            }));
            for _ in 0..polls {
                assert!(poll_once(future.as_mut()).is_pending());
            }
            std::thread::spawn(move || {
                drop(future);
                assert_eq!(now(), None);
            })
            .join()
            .unwrap();
            assert_eq!(*seen.lock().unwrap(), [Some(b)]);
        }
    }

    async fn drop_later(value: Dropped) {
        std::future::ready(()).await;
        let _value = value;
    }

    #[test]
    fn a_runtime_that_ends_drops_its_tasks_in_their_scope() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let (inner, a) = runtime.block_on(scope());
        let (value, seen) = noted();
        let (begun, wait) = std::sync::mpsc::channel();
        runtime.spawn(Scopes.scope(inner, async move {
            begun.send(()).unwrap();
            std::future::pending::<()>().await;
            drop(value);
        }));
        wait.recv().unwrap();
        drop(runtime);
        assert_eq!(*seen.lock().unwrap(), [Some(a)]);
        assert_eq!(now(), None);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn blocking_code_keeps_the_scope_of_its_thread() {
        let ((outer, a), (inner, b)) = (scope().await, scope().await);
        let work = Scopes.scope(outer, async move {
            tokio::task::block_in_place(|| {
                assert_eq!(now(), Some(a));
                let nested = Scopes.scope(inner, async {
                    tokio::task::yield_now().await;
                    now()
                });
                let nested = tokio::runtime::Handle::current().block_on(nested);
                assert_eq!((nested, now()), (Some(b), Some(a)));
            });
            assert_eq!(now(), Some(a));
            // Another thread, and another task, start outside.
            let blocking = tokio::task::spawn_blocking(now).await.unwrap();
            let task = tokio::spawn(async { now() }).await.unwrap();
            assert_eq!((blocking, task, now()), (None, None, Some(a)));
        });
        tokio::spawn(work).await.unwrap();
    }
}
