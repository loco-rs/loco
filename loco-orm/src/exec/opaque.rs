//! A value kept behind a trait object, for the types [`Db`](super::Db) contains that contain a
//! `Db` again.
//!
//! The compiler proves `Send` for a future by proving it for every type inside, and it cannot
//! reuse a proof that ran into a type it was still proving. With `Db` part of itself, each
//! `#[async_trait]` method that awaits a statement had the pool, the transaction and the registry
//! proven again from the start: about a second of compile time per method. A trait object says
//! it is `Send` without looking inside, so each of these fields ends the proof.

use std::ops::Deref;
use std::sync::Arc;

trait Held<T>: Send + Sync {
    fn held(&self) -> &T;
}

impl<T: Send + Sync> Held<T> for T {
    fn held(&self) -> &T {
        self
    }
}

pub(super) struct Opaque<T>(Arc<dyn Held<T>>);

impl<T: Send + Sync + 'static> Opaque<T> {
    pub(super) fn new(value: T) -> Self {
        Self(Arc::new(value))
    }
}

impl<T> Clone for Opaque<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Deref for Opaque<T> {
    type Target = T;

    fn deref(&self) -> &T {
        (*self.0).held()
    }
}
