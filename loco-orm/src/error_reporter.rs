//! Errors the ORM handled and went on from (Rails `ActiveSupport.error_reporter`): a [`LenientJson`](crate::types::LenientJson)
//! column whose text does not decode reads as `None`, and the failure is reported here. Each report is a
//! `tracing::warn!` on target `loco_orm::error`, and goes to every subscriber.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock};

use crate::error::Error;

type Subscriber = Arc<dyn Fn(&Error, &str) + Send + Sync>;

static SUBSCRIBERS: RwLock<Vec<(u64, Subscriber)>> = RwLock::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(0);

/// A subscriber of [`subscribe`]; dropping it ends the subscription.
#[derive(Debug)]
#[must_use = "the subscription ends when this is dropped"]
pub struct Subscription(u64);

impl Drop for Subscription {
    fn drop(&mut self) {
        let mut all = SUBSCRIBERS.write().unwrap_or_else(PoisonError::into_inner);
        all.retain(|(id, _)| *id != self.0);
    }
}

/// Call `f` with each reported error and its source, `"application.active_record"` in Rails and here
/// (Rails `ActiveSupport.error_reporter.subscribe`).
pub fn subscribe(f: impl Fn(&Error, &str) + Send + Sync + 'static) -> Subscription {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    SUBSCRIBERS
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .push((id, Arc::new(f)));
    Subscription(id)
}

/// Report an error that is not returned to the caller.
pub(crate) fn report(error: &Error) {
    const SOURCE: &str = "application.active_record";
    tracing::warn!(target: "loco_orm::error", source = SOURCE, "{error}");
    // Copied, so a subscriber may subscribe or end its own subscription.
    let all = SUBSCRIBERS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    for (_, subscriber) in all {
        subscriber(error, SOURCE);
    }
}
