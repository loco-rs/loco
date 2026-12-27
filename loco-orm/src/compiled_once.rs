//! Awaiting a large future through one function.
//!
//! The body of an `async fn` is compiled again in every codegen unit that polls it, in this crate
//! and in the crates that use it, and `#[inline(never)]` on the `async fn` does not change that.
//! [`once`] puts a function that is never inlined in between: the body is compiled into that one.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

pin_project_lite::pin_project! {
    /// See [`once`].
    pub struct Once<F> {
        #[pin]
        work: F,
    }
}

impl<F: Future> Future for Once<F> {
    type Output = F::Output;

    #[inline(never)]
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<F::Output> {
        self.project().work.poll(cx)
    }
}

/// `work`, polled through a call. For a future with a large body that is awaited in several places;
/// it takes no more room than `work` and allocates nothing.
pub const fn once<F: Future>(work: F) -> Once<F> {
    Once { work }
}
