//! Data steps: a Rust closure run on the migration's connection, in the
//! migration's transaction. Rails' `execute` of data SQL, typed: the closure gets the
//! migration's `Connection`, so models and queries work on it.

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use crate::error::Result;
use crate::exec::Connection;

/// What a data step returns.
pub type DataFuture<'a> = Pin<Box<dyn Future<Output = Result<()>> + Send + 'a>>;

pub type Run = dyn for<'a> Fn(&'a Connection) -> DataFuture<'a> + Send + Sync;

static NEXT: AtomicU64 = AtomicU64::new(1);

/// One data step: a closure and the name it is shown under.
#[derive(Clone)]
pub struct DataStep {
    pub(super) id: u64,
    pub(super) label: String,
    pub(super) work: Work,
}

/// What a data step does when the migration reaches it.
#[derive(Clone)]
pub enum Work {
    /// Call the closure.
    Run(Arc<Run>),
    /// Write a message (`Schema::say`).
    Say { message: String, subitem: bool },
    /// Write a message and start its clock (`Schema::say_with_time`).
    Start(String),
    /// Write how long it was since the last `Start`.
    Finish,
    /// A message inside `Schema::suppress_messages`.
    Suppressed,
}

impl std::fmt::Debug for DataStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "DataStep({} {})", self.id, self.label)
    }
}

impl DataStep {
    pub(super) fn new(
        label: &str,
        run: impl for<'a> Fn(&'a Connection) -> DataFuture<'a> + Send + Sync + 'static,
    ) -> Self {
        Self::of(label, Work::Run(Arc::new(run)))
    }

    pub(super) fn of(label: &str, work: Work) -> Self {
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            label: label.to_owned(),
            work,
        }
    }

    /// Keep the step from writing a message.
    pub(super) fn suppress(&mut self) {
        if !matches!(self.work, Work::Run(_)) {
            self.work = Work::Suppressed;
        }
    }
}
