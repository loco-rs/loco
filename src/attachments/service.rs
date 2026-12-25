//! The storage and signing the attachment methods, which take no `ctx`, use:
//! the app's in scope (a request, job or task), else that of the app whose
//! database is in scope (`ctx.db.scope(..)`). There is no process default, as
//! there is none for the database.

use std::{
    collections::BTreeMap,
    future::Future,
    sync::{Arc, Mutex, PoisonError, RwLock},
    time::Duration,
};

use bytes::Bytes;
use tokio::task::JoinHandle;

use super::{checksum, path_of, Blob};
use crate::{
    app::AppContext,
    config::Config,
    environment::Environment,
    orm::{Current, Db, MessageVerifier, Role, Timestamp},
    storage::Storage,
    Error, Result,
};

tokio::task_local! { static SCOPED: Arc<Service>; }

/// Each booted app's, by the pool of its database.
static APPS: RwLock<BTreeMap<u64, Arc<Service>>> = RwLock::new(BTreeMap::new());

static PENDING: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());

/// Waits for the file deletes a commit queued, so a process about to exit (a
/// task, a seed, a test) does not drop them.
pub async fn finish_deletes() {
    let pending = std::mem::take(&mut *PENDING.lock().unwrap_or_else(PoisonError::into_inner));
    for handle in pending {
        // A handle of a runtime that is gone errors; nothing to wait for.
        handle.await.ok();
    }
}

const BLOB: &str = "attachments/blob";
const SERVE: &str = "attachments/serve";
const SLOT: &str = "attachments/record";
const UPLOAD: &str = "attachments/upload";

pub struct Service {
    pub(crate) storage: Arc<Storage>,
    /// The app runs inside a test's transaction, which is never committed
    /// and runs no commit callbacks.
    pub(crate) in_test: bool,
    verifier: Option<MessageVerifier>,
}

impl Service {
    pub(crate) fn new(storage: Arc<Storage>, config: &Config, environment: &Environment) -> Self {
        // Its own key: a token signed here is not a signed id of the ORM's.
        let verifier = crate::db::signing_secret(config, environment)
            .and_then(|secret| MessageVerifier::new(format!("{secret}/attachments")).ok());
        Self {
            storage,
            verifier,
            in_test: false,
        }
    }

    pub(crate) fn of(ctx: &AppContext) -> Self {
        let mut service = Self::new(ctx.storage.clone(), &ctx.config, &ctx.environment);
        service.in_test = ctx.db.is_pinned();
        service
    }

    pub(crate) fn into_arc(self) -> Arc<Self> {
        Arc::new(self)
    }

    pub(crate) fn scope<F: Future>(self: Arc<Self>, future: F) -> impl Future<Output = F::Output> {
        SCOPED.scope(self, future)
    }

    /// Runs `f` with this service in scope: the synchronous [`scope`](Self::scope).
    #[cfg(feature = "testing")]
    pub(crate) fn sync_scope<R>(self: &Arc<Self>, f: impl FnOnce() -> R) -> R {
        SCOPED.sync_scope(self.clone(), f)
    }

    fn verifier(&self) -> Result<&MessageVerifier> {
        self.verifier.as_ref().ok_or_else(|| {
            Error::string("set `auth.session.secret` to sign attachment URLs and uploads")
        })
    }

    fn sign<T: serde::Serialize>(
        &self,
        value: &T,
        purpose: &str,
        expires_in: Option<Duration>,
    ) -> Result<String> {
        let expires = expires_in
            .and_then(|d| chrono::Duration::from_std(d).ok())
            .map(|d| crate::clock::now() + d);
        Ok(self.verifier()?.generate(value, Some(purpose), expires)?)
    }

    fn verify<T: serde::de::DeserializeOwned>(
        &self,
        token: &str,
        purpose: &str,
    ) -> Result<Option<T>> {
        let now: Timestamp = crate::clock::now();
        Ok(self.verifier()?.verified(token, Some(purpose), now, None))
    }

    pub(crate) fn sign_blob(&self, id: i64) -> Result<String> {
        self.sign(&id, BLOB, None)
    }

    pub(crate) fn verify_blob(&self, token: &str) -> Result<Option<i64>> {
        self.verify(token, BLOB)
    }

    /// The token of a public URL: it reads the file, and cannot attach it.
    pub(crate) fn sign_serve(&self, id: i64) -> Result<String> {
        self.sign(&id, SERVE, None)
    }

    pub(crate) fn verify_serve(&self, token: &str) -> Result<Option<i64>> {
        self.verify(token, SERVE)
    }

    pub(crate) fn sign_slot(&self, record_type: &str, id: &str, name: &str) -> Result<String> {
        self.sign(&(record_type, id, name), SLOT, None)
    }

    pub(crate) fn verify_slot(&self, token: &str) -> Result<Option<(String, String, String)>> {
        self.verify(token, SLOT)
    }

    pub(crate) fn sign_upload(&self, id: i64, expires_in: Duration) -> Result<String> {
        self.sign(&id, UPLOAD, Some(expires_in))
    }

    pub(crate) fn verify_upload(&self, token: &str) -> Result<Option<i64>> {
        self.verify(token, UPLOAD)
    }

    pub(crate) async fn upload(&self, key: &str, data: &Bytes) -> Result<()> {
        Ok(self.storage.upload(&path_of(key), data).await?)
    }

    /// Checks that a directly uploaded blob's file arrived whole.
    pub(crate) async fn verify_uploaded(&self, blob: &Blob) -> Result<()> {
        let path = path_of(&blob.storage_key);
        let incomplete = || Error::BadRequest("the file was not uploaded".to_string());
        if !self.storage.exists(&path).await? {
            return Err(incomplete());
        }
        let size = self.storage.stat(&path).await?.content_length;
        let size = match size {
            Some(size) => size,
            None => self.storage.download::<Vec<u8>>(&path).await?.len() as u64,
        };
        if u64::try_from(blob.byte_size) != Ok(size) {
            return Err(incomplete());
        }
        Ok(())
    }

    /// Removes files. A failure leaves an orphan and is logged, not returned:
    /// the rows are already gone.
    pub(crate) async fn delete(&self, keys: &[String]) {
        for key in keys {
            if let Err(error) = self.storage.delete(&path_of(key)).await {
                tracing::warn!(key, %error, "could not delete an attachment's file");
            }
        }
    }

    /// Removes files in the background; [`finish_deletes`] waits for them.
    pub(crate) fn delete_later(self: Arc<Self>, keys: Vec<String>) {
        if tokio::runtime::Handle::try_current().is_ok() {
            let handle = crate::spawn(async move { self.delete(&keys).await });
            let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
            pending.retain(|h| !h.is_finished());
            pending.push(handle);
        }
    }

    /// Removes files once the rows that named them are committed: now, unless
    /// an outer transaction is still open.
    pub(crate) async fn delete_committed(self: Arc<Self>, keys: Vec<String>) -> Result<()> {
        use crate::orm::Executor as _;
        if keys.is_empty() {
            return Ok(());
        }
        let current = crate::orm::Current::get()?;
        // Not the transaction a test runs in, which is never committed: only a
        // block the app opened is waited for, as in Rails.
        match current.__tx_ref().filter(|_| current.__in_block()) {
            Some(tx) => tx.after_commit(move || self.delete_later(keys)),
            None => self.delete(&keys).await,
        }
        Ok(())
    }
}

/// Checksum of an uploaded body against the blob that was declared.
pub fn matches_declared(blob: &Blob, data: &[u8]) -> bool {
    u64::try_from(blob.byte_size) == Ok(data.len() as u64)
        && blob.checksum.as_deref().is_none_or(|c| c == checksum(data))
}

/// Records the app whose database is `db`.
pub fn register(db: &Db, service: Arc<Service>) {
    APPS.write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(db.pool_id(Role::Writing), service);
}

/// The service in scope only, without the process default: what a spawned task
/// inherits.
pub fn scoped() -> Option<Arc<Service>> {
    SCOPED.try_with(Clone::clone).ok()
}

pub fn current() -> Result<Arc<Service>> {
    if let Ok(service) = SCOPED.try_with(Clone::clone) {
        return Ok(service);
    }
    Current::db()
        .map(|db| db.pool_id(Role::Writing))
        .and_then(|pool| {
            APPS.read()
                .unwrap_or_else(PoisonError::into_inner)
                .get(&pool)
                .cloned()
        })
        .ok_or_else(|| {
            Error::string("no storage in scope: run inside the app's `ctx.db.scope(..)`")
        })
}
