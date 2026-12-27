//! The scope of the running task, set while a future is polled: what `tokio::task_local!` does,
//! with everything that does not depend on the future compiled once. Every terminal of every model is
//! awaited in one of these, and tokio's costs some 500 lines of code for each.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::task::{ready, Context, Poll};

use super::TaskScope;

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
            scope: Some(scope),
            future: Some(future),
        }
    }

    /// `f` run in `scope`.
    pub(super) fn sync_scope<R>(&self, scope: TaskScope, f: impl FnOnce() -> R) -> R {
        let mut scope = Some(scope);
        let _inside = Inside::of(&mut scope);
        f()
    }

    /// `f` of the scope now, `None` outside every one.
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

pin_project_lite::pin_project! {
    /// A future in the scope it was given ([`Scopes::scope`]).
    #[doc(hidden)]
    pub struct Scoped<F> {
        scope: Option<TaskScope>,
        #[pin]
        future: Option<F>,
    }

    impl<F> PinnedDrop for Scoped<F> {
        fn drop(this: Pin<&mut Self>) {
            let mut this = this.project();
            if this.future.is_some() {
                let _inside = Inside::of(this.scope);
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
        let _inside = Inside::of(this.scope);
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
