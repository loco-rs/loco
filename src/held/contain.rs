//! A queue, a storage and a cache that refuse writes, and for a console session
//! a context whose mail is captured too.
//!
//! The database refuses writes by itself (`loco_orm::Db::pinned_protected`).
//! This covers the rest of what a handler reaches through `ctx`, and with
//! [`super::held`] the connections Loco opens for the app outside of it. Code
//! that goes around Loco (a connection of its own, a file, a process) is not
//! contained.

use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use async_trait::async_trait;
use bytes::Bytes;
use chrono::{DateTime, Utc};
use serde_json::Value as JsonValue;

#[cfg(all(feature = "console", loco_db))]
use crate::{app::AppContext, config::WorkerMode};
use crate::{
    bgworker::{Job, JobHandler, JobStatus, Queue, QueueProvider, RetryPolicy},
    storage::{
        drivers::{
            GetResponse, ListEntry, PresignPutOptions, PresignedRequest, StoreDriver,
            UploadResponse,
        },
        strategies::StorageStrategy,
        stream::BytesStream,
        Storage, StorageError, StorageResult,
    },
    Error, Result,
};
#[cfg(any(feature = "redis", test, all(feature = "console", loco_db)))]
use crate::{
    cache::{drivers::CacheDriver, Cache, CacheError, CacheResult},
    clock::Clock,
};

/// What the session refused since it was last asked, so a refusal a handler or
/// a script swallowed still counts.
#[derive(Clone)]
pub struct Refusals {
    log: Arc<Mutex<Vec<String>>>,
    /// Databases besides the session's, which keep what they refused.
    #[cfg(loco_db)]
    databases: Arc<Mutex<Vec<loco_orm::Db>>>,
    /// `the session is read-only`, how every message begins.
    because: &'static str,
}

impl Refusals {
    pub fn new(because: &'static str) -> Self {
        Self {
            log: Arc::default(),
            #[cfg(loco_db)]
            databases: Arc::default(),
            because,
        }
    }

    /// Notes that `what` was refused and gives the message for the caller.
    pub fn refuse(&self, what: &str) -> String {
        let message = format!("{}: {what} refused", self.because);
        self.log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(message.clone());
        message
    }

    /// What to say about `mails` that were made and not sent.
    #[cfg(all(feature = "console", loco_db))]
    fn held(&self, mails: usize) -> Option<String> {
        let what = match mails {
            0 => return None,
            1 => "1 mail was".to_string(),
            n => format!("{n} mails were"),
        };
        Some(format!("{}: {what} not sent", self.because))
    }

    /// Counts what `db` refuses too.
    #[cfg(loco_db)]
    pub fn watch(&self, db: loco_orm::Db) {
        self.databases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(db);
    }

    pub fn take(&self) -> Vec<String> {
        let all = std::mem::take(&mut *self.log.lock().unwrap_or_else(PoisonError::into_inner));
        #[cfg(loco_db)]
        let all = {
            let databases = self
                .databases
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let refused = databases.iter().flat_map(loco_orm::Db::take_refusals);
            all.into_iter().chain(refused).collect()
        };
        all
    }
}

/// The mail of a session that sends none. The app is told that it was sent, so
/// the session has to say that it was not.
#[cfg(all(feature = "console", loco_db))]
pub struct HeldMail {
    #[cfg(feature = "mailer")]
    mailer: crate::mailer::EmailSender,
    said: usize,
    refusals: Refusals,
}

#[cfg(all(feature = "console", loco_db))]
impl HeldMail {
    /// Of a context that [`contain`] returned.
    #[cfg_attr(not(feature = "mailer"), allow(unused_variables))]
    pub fn of(ctx: &AppContext, refusals: &Refusals) -> Self {
        Self {
            #[cfg(feature = "mailer")]
            mailer: ctx.mailer.clone(),
            said: 0,
            refusals: refusals.clone(),
        }
    }

    fn count(&self) -> usize {
        #[cfg(feature = "mailer")]
        return self.mailer.taken();
        #[cfg(not(feature = "mailer"))]
        0
    }

    /// A notice about the mails since the last call.
    pub fn notice(&mut self) -> Option<String> {
        let count = self.count();
        let new = count - std::mem::replace(&mut self.said, count);
        self.refusals.held(new)
    }
}

/// `ctx` with everything but reads taken out of its mailer, queue, storage and
/// cache.
#[cfg(all(feature = "console", loco_db))]
pub fn contain(mut ctx: AppContext, refusals: &Refusals) -> AppContext {
    #[cfg(feature = "mailer")]
    {
        ctx.mailer = crate::mailer::EmailSender::stub();
    }
    // Whatever the mode, a job goes to the queue below: run in this process it
    // would do its work here.
    ctx.config.workers.mode = WorkerMode::BackgroundQueue;
    ctx.queue_provider = Some(Arc::new(read_only_queue(
        ctx.queue_provider.take(),
        refusals,
    )));
    ctx.storage = Arc::new(read_only_storage(&ctx.storage, refusals));
    ctx.cache = Arc::new(read_only_cache(Arc::clone(&ctx.cache), refusals));
    // Attachments find their storage through the database, not through `ctx`.
    crate::attachments::register(&ctx.db, Arc::new(crate::attachments::Service::of(&ctx)));
    ctx
}

pub fn read_only_queue(inner: Option<Arc<Queue>>, refusals: &Refusals) -> Queue {
    Queue::from_provider(Arc::new(ReadOnlyQueue {
        inner,
        refusals: refusals.clone(),
        hold: false,
    }))
}

#[cfg(any(feature = "redis", test, all(feature = "console", loco_db)))]
pub fn read_only_cache(inner: Arc<Cache>, refusals: &Refusals) -> Cache {
    Cache::new(Box::new(ReadOnlyCache {
        inner,
        refusals: refusals.clone(),
    }))
}

/// The jobs of a sandbox outside production. The queue has connections of its
/// own, so a job put on it would outlive the session and be run by a worker: it
/// is held instead. Rails gets there by rolling the job's row back. A job that
/// would run in this process does so at once, in the session's transaction.
#[cfg(all(feature = "console", loco_db))]
pub fn sandbox_jobs(mut ctx: AppContext) -> AppContext {
    match ctx.config.workers.mode {
        WorkerMode::BackgroundQueue => {
            ctx.queue_provider = Some(Arc::new(Queue::from_provider(Arc::new(ReadOnlyQueue {
                inner: ctx.queue_provider.take(),
                refusals: Refusals::new("the session is a sandbox"),
                hold: true,
            }))));
        }
        WorkerMode::BackgroundAsync => ctx.config.workers.mode = WorkerMode::ForegroundBlocking,
        WorkerMode::ForegroundBlocking => {}
    }
    ctx
}

struct ReadOnlyQueue {
    inner: Option<Arc<Queue>>,
    refusals: Refusals,
    /// A job is accepted and goes nowhere, instead of being refused.
    hold: bool,
}

impl ReadOnlyQueue {
    fn refuse<T>(&self, what: &str) -> Result<T> {
        Err(Error::Message(self.refusals.refuse(what)))
    }

    fn enqueued(&self, class: &str) -> Result<Option<String>> {
        if self.hold {
            tracing::warn!(
                job = class,
                "sandbox: the job is held, no worker will run it"
            );
            return Ok(Some(uuid::Uuid::new_v4().to_string()));
        }
        self.refuse(&format!("enqueueing the job `{class}`"))
    }
}

#[async_trait]
impl QueueProvider for ReadOnlyQueue {
    async fn enqueue(
        &self,
        class: String,
        _queue: Option<String>,
        _args: JsonValue,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
    ) -> Result<Option<String>> {
        self.enqueued(&class)
    }

    async fn enqueue_at(
        &self,
        class: String,
        _queue: Option<String>,
        _args: JsonValue,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
        _run_at: DateTime<Utc>,
    ) -> Result<Option<String>> {
        self.enqueued(&class)
    }

    async fn enqueue_unique(
        &self,
        class: String,
        _queue: Option<String>,
        _args: JsonValue,
        _tags: Option<Vec<String>>,
        _priority: Option<i32>,
        _key: String,
    ) -> Result<Option<String>> {
        self.enqueued(&class)
    }

    async fn register_handler(&self, _name: String, _handler: JobHandler) -> Result<()> {
        Ok(())
    }

    async fn set_retry_policy(&self, _name: String, _policy: RetryPolicy) -> Result<()> {
        Ok(())
    }

    async fn run(&self, _tags: Vec<String>) -> Result<()> {
        self.refuse("running jobs")
    }

    async fn setup(&self) -> Result<()> {
        self.refuse("setting up the queue")
    }

    async fn clear(&self) -> Result<()> {
        self.refuse("clearing the queue")
    }

    async fn ping(&self) -> Result<()> {
        match &self.inner {
            Some(queue) => queue.ping().await,
            None => Ok(()),
        }
    }

    async fn get_jobs(
        &self,
        status: Option<&Vec<JobStatus>>,
        age_days: Option<i64>,
    ) -> Result<Vec<Job>> {
        match &self.inner {
            Some(queue) => queue.get_jobs(status, age_days).await,
            None => Ok(Vec::new()),
        }
    }

    async fn get_job(&self, id: &str) -> Result<Option<Job>> {
        match &self.inner {
            Some(queue) => queue.get_job(id).await,
            None => Ok(None),
        }
    }

    async fn cancel_jobs_by_name(&self, _name: &str) -> Result<()> {
        self.refuse("cancelling jobs")
    }

    async fn clear_by_status(&self, _status: Vec<JobStatus>) -> Result<()> {
        self.refuse("deleting jobs")
    }

    async fn clear_jobs_older_than(
        &self,
        _age_days: i64,
        _status: Option<&Vec<JobStatus>>,
    ) -> Result<()> {
        self.refuse("deleting jobs")
    }

    async fn requeue(&self, _age_minutes: &i64) -> Result<()> {
        self.refuse("requeueing jobs")
    }

    async fn retry_failed(&self, _id: Option<&str>) -> Result<u64> {
        self.refuse("retrying jobs")
    }

    fn describe(&self) -> String {
        self.inner
            .as_ref()
            .map_or_else(|| "no queue".to_string(), |queue| queue.describe())
    }

    fn shutdown(&self) -> Result<()> {
        Ok(())
    }
}

pub fn read_only_storage(inner: &Arc<Storage>, refusals: &Refusals) -> Storage {
    let stores: BTreeMap<String, Box<dyn StoreDriver>> = inner
        .stores
        .keys()
        .map(|name| {
            let store: Box<dyn StoreDriver> = Box::new(ReadOnlyStore {
                name: name.clone(),
                inner: Arc::clone(inner),
                refusals: refusals.clone(),
            });
            (name.clone(), store)
        })
        .collect();
    Storage::new(
        stores,
        Box::new(ReadOnlyStrategy {
            inner: Arc::clone(inner),
            refusals: refusals.clone(),
        }),
    )
}

fn storage_refused<T>(refusals: &Refusals, what: &str, path: &Path) -> StorageResult<T> {
    let message = refusals.refuse(&format!("{what} `{}` in storage", path.display()));
    Err(StorageError::Any(message.into()))
}

/// The app's strategy over the app's stores, for reads only. The `storage` a
/// call names is the contained one, so the inner storage is passed on instead.
struct ReadOnlyStrategy {
    inner: Arc<Storage>,
    refusals: Refusals,
}

#[async_trait]
impl StorageStrategy for ReadOnlyStrategy {
    async fn upload(&self, _: &Storage, path: &Path, _: &Bytes) -> StorageResult<()> {
        storage_refused(&self.refusals, "writing", path)
    }

    async fn download(&self, _: &Storage, path: &Path) -> StorageResult<Bytes> {
        self.inner.strategy.download(&self.inner, path).await
    }

    async fn delete(&self, _: &Storage, path: &Path) -> StorageResult<()> {
        storage_refused(&self.refusals, "deleting", path)
    }

    async fn rename(&self, _: &Storage, from: &Path, _: &Path) -> StorageResult<()> {
        storage_refused(&self.refusals, "renaming", from)
    }

    async fn copy(&self, _: &Storage, _: &Path, to: &Path) -> StorageResult<()> {
        storage_refused(&self.refusals, "writing", to)
    }

    async fn exists(&self, _: &Storage, path: &Path) -> StorageResult<bool> {
        self.inner.strategy.exists(&self.inner, path).await
    }

    async fn list(
        &self,
        _: &Storage,
        path: &Path,
        recursive: bool,
    ) -> StorageResult<Vec<ListEntry>> {
        self.inner.strategy.list(&self.inner, path, recursive).await
    }

    async fn stat(&self, _: &Storage, path: &Path) -> StorageResult<ListEntry> {
        self.inner.strategy.stat(&self.inner, path).await
    }

    async fn presign_get(
        &self,
        _: &Storage,
        path: &Path,
        expire: Duration,
    ) -> StorageResult<PresignedRequest> {
        self.inner
            .strategy
            .presign_get(&self.inner, path, expire)
            .await
    }

    async fn presign_put(
        &self,
        _: &Storage,
        path: &Path,
        _: Duration,
        _: PresignPutOptions,
    ) -> StorageResult<PresignedRequest> {
        storage_refused(&self.refusals, "signing an upload of", path)
    }

    async fn download_stream(&self, _: &Storage, path: &Path) -> StorageResult<BytesStream> {
        self.inner.strategy.download_stream(&self.inner, path).await
    }

    async fn upload_stream(&self, _: &Storage, path: &Path, _: BytesStream) -> StorageResult<()> {
        storage_refused(&self.refusals, "writing", path)
    }
}

/// One of the app's stores, for code that names it instead of the strategy.
struct ReadOnlyStore {
    name: String,
    inner: Arc<Storage>,
    refusals: Refusals,
}

impl ReadOnlyStore {
    fn store(&self) -> StorageResult<&dyn StoreDriver> {
        self.inner
            .stores
            .get(&self.name)
            .map(AsRef::as_ref)
            .ok_or_else(|| StorageError::StoreNotFound(self.name.clone()))
    }
}

#[async_trait]
impl StoreDriver for ReadOnlyStore {
    async fn upload(&self, path: &Path, _: &Bytes) -> StorageResult<UploadResponse> {
        storage_refused(&self.refusals, "writing", path)
    }

    async fn get(&self, path: &Path) -> StorageResult<GetResponse> {
        self.store()?.get(path).await
    }

    async fn delete(&self, path: &Path) -> StorageResult<()> {
        storage_refused(&self.refusals, "deleting", path)
    }

    async fn rename(&self, from: &Path, _: &Path) -> StorageResult<()> {
        storage_refused(&self.refusals, "renaming", from)
    }

    async fn copy(&self, _: &Path, to: &Path) -> StorageResult<()> {
        storage_refused(&self.refusals, "writing", to)
    }

    async fn exists(&self, path: &Path) -> StorageResult<bool> {
        self.store()?.exists(path).await
    }

    async fn list(&self, path: &Path, recursive: bool) -> StorageResult<Vec<ListEntry>> {
        self.store()?.list(path, recursive).await
    }

    async fn stat(&self, path: &Path) -> StorageResult<ListEntry> {
        self.store()?.stat(path).await
    }

    async fn presign_get(&self, path: &Path, expire: Duration) -> StorageResult<PresignedRequest> {
        self.store()?.presign_get(path, expire).await
    }

    async fn presign_put(
        &self,
        path: &Path,
        _: Duration,
        _: PresignPutOptions,
    ) -> StorageResult<PresignedRequest> {
        storage_refused(&self.refusals, "signing an upload of", path)
    }

    async fn get_stream(&self, path: &Path) -> StorageResult<BytesStream> {
        self.store()?.get_stream(path).await
    }

    async fn upload_stream(&self, path: &Path, _: BytesStream) -> StorageResult<UploadResponse> {
        storage_refused(&self.refusals, "writing", path)
    }
}

#[cfg(any(feature = "redis", test, all(feature = "console", loco_db)))]
struct ReadOnlyCache {
    inner: Arc<Cache>,
    refusals: Refusals,
}

#[cfg(any(feature = "redis", test, all(feature = "console", loco_db)))]
impl ReadOnlyCache {
    fn refuse<T>(&self, what: &str, key: &str) -> CacheResult<T> {
        let message = self
            .refusals
            .refuse(&format!("{what} `{key}` in the cache"));
        Err(CacheError::Any(message.into()))
    }
}

#[cfg(any(feature = "redis", test, all(feature = "console", loco_db)))]
#[async_trait]
impl CacheDriver for ReadOnlyCache {
    async fn ping(&self) -> CacheResult<()> {
        self.inner.driver.ping().await
    }

    async fn contains_key(&self, key: &str) -> CacheResult<bool> {
        self.inner.driver.contains_key(key).await
    }

    async fn get(&self, key: &str) -> CacheResult<Option<String>> {
        self.inner.driver.get(key).await
    }

    async fn insert(&self, key: &str, _: &str) -> CacheResult<()> {
        self.refuse("writing", key)
    }

    async fn insert_with_expiry(&self, key: &str, _: &str, _: Duration) -> CacheResult<()> {
        self.refuse("writing", key)
    }

    async fn remove(&self, key: &str) -> CacheResult<()> {
        self.refuse("removing", key)
    }

    async fn clear(&self) -> CacheResult<()> {
        self.refuse("clearing", "*")
    }

    async fn increment(&self, key: &str, _: i64, _: Option<Duration>) -> CacheResult<i64> {
        self.refuse("incrementing", key)
    }

    async fn try_lock(&self, key: &str, _: &str, _: Duration) -> CacheResult<bool> {
        self.refuse("locking", key)
    }

    async fn extend_lock(&self, key: &str, _: &str, _: Duration) -> CacheResult<bool> {
        self.refuse("locking", key)
    }

    async fn unlock(&self, key: &str, _: &str) -> CacheResult<bool> {
        self.refuse("unlocking", key)
    }

    fn clock(&self) -> Option<&Clock> {
        self.inner.driver.clock()
    }
}
