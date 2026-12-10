//! `dependent: :destroy_async` (Rails `DestroyAssociationAsyncJob`, D1859d). When an owner with a
//! `destroy_async` relation is destroyed, its children are *not* destroyed in the owner's transaction:
//! once that transaction commits, a [`DestroyJob`] naming them is handed to the pool's
//! [`AsyncDestroyer`]. A Loco app registers one that puts the job on its background queue
//! ([`ConnectOptions::async_destroyer`](crate::ConnectOptions::async_destroyer)); with none registered the
//! job runs at once, in process, after the commit (Rails with the `:inline` queue adapter). A rolled back
//! owner enqueues nothing, as Rails enqueues from `after_commit`.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::error::{Error, Op, Result};
use crate::exec::{Db, Deferred, Executor};
use crate::model::{Keyed, Model};


type JobBody = Box<
    dyn for<'a> FnOnce(&'a Db) -> Pin<Box<dyn Future<Output = Result<u64>> + Send + 'a>> + Send,
>;

/// The children of one destroyed owner, still to be destroyed. Run it later with [`DestroyJob::run`], on
/// any task or worker that holds a [`Db`] of the same database.
pub struct DestroyJob {
    model: &'static str,
    table: &'static str,
    ids: Vec<String>,
    body: JobBody,
}

impl DestroyJob {
    pub(crate) fn of<T: Keyed + 'static>(keys: Vec<T::Key>) -> Self {
        let ids = keys.iter().map(|k| format!("{k:?}")).collect();
        Self {
            model: T::NAME,
            table: T::TABLE,
            ids,
            body: Box::new(move |db| {
                Box::pin(async move {
                    // `association_class.where(pk => ids).find_each(&:destroy)`: each row through its own
                    // delete (callbacks and dependents run); a row already gone is skipped.
                    let mut destroyed = 0;
                    for key in keys {
                        match T::find(key, db).await {
                            Ok(row) => {
                                crate::write::delete_record::<T, Db>(&row, db).await?;
                                destroyed += 1;
                            }
                            Err(Error::NotFound { .. }) => {}
                            Err(other) => return Err(other),
                        }
                    }
                    Ok(destroyed)
                })
            }),
        }
    }

    /// The model of the children (`Bin`).
    #[must_use]
    pub const fn model(&self) -> &'static str {
        self.model
    }

    /// The children's table.
    #[must_use]
    pub const fn table(&self) -> &'static str {
        self.table
    }

    /// The keys of the children, as text (a queue payload: Rails' `association_ids`).
    #[must_use]
    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    /// Destroy the children; the number destroyed.
    ///
    /// # Errors
    /// The first failing delete.
    pub async fn run(self, db: &Db) -> Result<u64> {
        (self.body)(db).await
    }
}

/// Where a `destroy_async` job goes (Rails' Active Job queue adapter). `enqueue` is called after the owner's
/// transaction commits; the app queues the job and calls [`DestroyJob::run`] from a worker.
pub trait AsyncDestroyer: Send + Sync + 'static {
    /// Take the job. An error is returned to the caller of the owner's delete, after the commit.
    ///
    /// # Errors
    /// Whatever the queue refuses with.
    fn enqueue(&self, job: DestroyJob) -> Result<()>;
}

/// Hand `job` over after the commit of the transaction `db` is in (at once when it is in none).
pub(crate) async fn enqueue_after_commit<E: Executor>(job: DestroyJob, db: &E) -> Result<()> {
    async fn dispatch(job: DestroyJob, pool: &Db) -> Result<()> {
        match pool.async_destroyer() {
            Some(destroyer) => destroyer.enqueue(job),
            None => job.run(pool).await.map(|_| ()),
        }
    }
    if db.__in_transaction() {
        db.__defer(
            Deferred::new(Op::Delete, |_| Ok(()), |_| Ok(())).writing(
                |_, _| Box::pin(async { Ok(()) }),
                move |_, pool| Box::pin(async move { dispatch(job, pool).await }),
            ),
        )
    } else if let Some(pool) = db.__pool() {
        dispatch(job, pool).await
    } else {
        Err(Error::Configuration(
            "`dependent: :destroy_async` needs a pool or a transaction".to_owned(),
        ))
    }
}

impl std::fmt::Debug for DestroyJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DestroyJob")
            .field("model", &self.model)
            .field("ids", &self.ids)
            .finish()
    }
}

pub(crate) type Registered = Arc<dyn AsyncDestroyer>;
