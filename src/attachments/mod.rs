//! Files attached to records: Rails' Active Storage.
//!
//! Declare the attachment on the model:
//!
//! ```rust,ignore
//! #[model(crate = loco_rs::orm, timestamps)]
//! #[has_one_attached(avatar)]
//! #[has_many_attached(photos)]
//! pub struct User {
//!     pub id: Id<User>,
//!     pub name: String,
//! }
//! ```
//!
//! create the two tables with `cargo loco generate attachments`, and then:
//!
//! ```rust,ignore
//! user.avatar().attach(Upload::from_field(field).await?).await?;
//! let src = user.avatar().url(&ctx)?;          // no query: safe in a list
//! user.photos().attach(Upload::new("cat.png", bytes)).await?;
//! for photo in user.photos().blobs().await? {
//!     let href = photo.url(&ctx)?;
//! }
//! user.avatar().purge().await?;
//! ```
//!
//! The file goes to `ctx.storage`; its metadata to `loco_blobs`, and what it is
//! attached to in `loco_attachments`, by the record's table name and id.
//! Destroying a record purges its attachments (a soft delete keeps them). As in
//! Rails, `delete` and `delete_all` run no callbacks and so purges nothing, and an
//! attachment declared on a single-table subtype is purged only when the
//! record is deleted as that subtype.
//!
//! An attachment URL is signed and does not expire: whoever holds it can read
//! the file.
//!
//! The two tables live in the app's default database, and the models that
//! declare attachments must too.
//!
//! [`routes`] serves the files, and [`direct_upload_routes`] lets a browser
//! upload straight to the storage service.

mod routes;
mod service;
#[cfg(test)]
mod tests;

use std::{collections::HashSet, fmt::Display, future::Future, path::Path, time::Duration};

use axum::extract::multipart::Field;
use bytes::Bytes;
use futures_util::future::BoxFuture;
use md5::{Digest, Md5};

pub use routes::{direct_upload_routes, routes};
pub(crate) use service::{current, finish_deletes, register, scoped, Service};

use crate::{
    app::AppContext,
    orm::{self, prelude::*, Executor, Keyed, Model},
    Error, Result,
};

/// A stored file: Rails' `ActiveStorage::Blob`.
#[model(crate = crate::orm, table_name = "loco_blobs")]
pub struct Blob {
    pub id: Id<Blob>,
    /// Where the file is in the storage service (the `key` column).
    #[column(name = "key")]
    pub storage_key: String,
    pub filename: String,
    pub content_type: Option<String>,
    /// Free for the app, as JSON.
    pub metadata: Option<String>,
    pub byte_size: i64,
    /// Base64 of the file's MD5.
    pub checksum: Option<String>,
    pub created_at: Timestamp,
}

/// What a [`Blob`] is attached to: Rails' `ActiveStorage::Attachment`.
#[model(crate = crate::orm, table_name = "loco_attachments")]
#[belongs_to(blob: Blob)]
pub struct Attachment {
    pub id: Id<Attachment>,
    pub name: String,
    pub record_type: String,
    pub record_id: String,
    pub created_at: Timestamp,
}

/// A file to attach.
#[derive(Debug, Clone)]
pub struct Upload {
    filename: String,
    content_type: Option<String>,
    data: Bytes,
}

impl Upload {
    /// `data` named `filename`. The content type is guessed from the name
    /// unless [`Upload::content_type`] sets one.
    pub fn new(filename: impl Into<String>, data: impl Into<Bytes>) -> Self {
        Self {
            filename: filename.into(),
            content_type: None,
            data: data.into(),
        }
    }

    /// Sets the content type.
    #[must_use]
    pub fn content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into());
        self
    }

    /// The file field of a multipart form.
    ///
    /// # Errors
    ///
    /// When the field cannot be read (a body over the payload limit, say).
    pub async fn from_field(field: Field<'_>) -> Result<Self> {
        let filename = field.file_name().unwrap_or("file").to_string();
        let content_type = field.content_type().map(ToString::to_string);
        let data = field
            .bytes()
            .await
            .map_err(|e| Error::BadRequest(e.body_text()))?;
        Ok(Self {
            filename,
            content_type,
            data,
        })
    }

    /// A file on disk, named after it.
    ///
    /// # Errors
    ///
    /// When the file cannot be read.
    pub async fn from_path(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let data = tokio::fs::read(path).await?;
        let filename = path
            .file_name()
            .map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
        Ok(Self::new(filename, data))
    }
}

/// What `attach` takes: a new file, a stored blob, or the signed id a direct
/// upload answered with.
#[derive(Debug, Clone)]
pub enum Attachable {
    /// A file to store.
    Upload(Upload),
    /// An already stored blob.
    Blob(Blob),
    /// [`Blob::signed_id`], as a form posts it after a direct upload.
    SignedId(String),
}

impl From<Upload> for Attachable {
    fn from(upload: Upload) -> Self {
        Self::Upload(upload)
    }
}

impl From<Blob> for Attachable {
    fn from(blob: Blob) -> Self {
        Self::Blob(blob)
    }
}

impl From<&str> for Attachable {
    fn from(signed_id: &str) -> Self {
        Self::SignedId(signed_id.to_string())
    }
}

impl From<String> for Attachable {
    fn from(signed_id: String) -> Self {
        Self::SignedId(signed_id)
    }
}

/// The base64 MD5 of `data`, Rails' blob checksum.
pub(crate) fn checksum(data: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(Md5::digest(data))
}

/// The filename without directories, control characters or the characters
/// Rails' `ActiveStorage::Filename#sanitized` replaces.
pub(crate) fn sanitize_filename(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || "%$|:;<>*?\"'\t\r\n".contains(c) {
                '-'
            } else {
                c
            }
        })
        .take(255)
        .collect();
    if matches!(clean.as_str(), "" | "." | "..") {
        "file".to_string()
    } else {
        clean
    }
}

/// The storage path of `key`.
pub(crate) fn path_of(key: &str) -> std::path::PathBuf {
    Path::new("blobs").join(key)
}

pub(crate) fn new_key() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn content_type_for(upload: &Upload) -> String {
    upload
        .content_type
        .as_deref()
        .filter(|t| !t.is_empty() && *t != "application/octet-stream")
        .map_or_else(
            || {
                mime_guess::from_path(&upload.filename)
                    .first_or_octet_stream()
                    .to_string()
            },
            ToString::to_string,
        )
}

impl Blob {
    /// Stores `upload` and records it, attached to nothing yet. Inside a
    /// transaction that rolls back, the file is removed again.
    ///
    /// # Errors
    ///
    /// When the storage service or the database refuses.
    pub async fn create_and_upload(upload: Upload) -> Result<Self> {
        boxed(Self::store(upload)).await
    }

    async fn store(upload: Upload) -> Result<Self> {
        let service = current()?;
        let key = new_key();
        let content_type = content_type_for(&upload);
        let byte_size =
            i64::try_from(upload.data.len()).map_err(|_| Error::string("the file is too large"))?;
        let digest = checksum(&upload.data);
        service.upload(&key, &upload.data).await?;
        let created = Self::new()
            .set(Self::storage_key, key.clone())
            .set(Self::filename, sanitize_filename(&upload.filename))
            .set(Self::content_type, Some(content_type))
            .set(Self::byte_size, byte_size)
            .set(Self::checksum, Some(digest))
            .create()
            .await;
        match created {
            Ok(blob) => {
                // Dropped at once when there is no transaction to roll back.
                orm::Current::get()?.after_rollback(move || service.delete_later(vec![key]));
                Ok(blob)
            }
            Err(error) => {
                service.delete(&[key]).await;
                Err(error.into())
            }
        }
    }

    /// The file's bytes.
    ///
    /// # Errors
    ///
    /// When the storage service cannot read it.
    pub async fn download(&self) -> Result<Bytes> {
        Ok(current()?
            .storage
            .download::<Vec<u8>>(&path_of(&self.storage_key))
            .await?
            .into())
    }

    /// The signed reference a form posts to attach this blob.
    ///
    /// # Errors
    ///
    /// Without a signing secret.
    pub fn signed_id(&self) -> Result<String> {
        current()?.sign_blob(*self.id.get())
    }

    /// The blob `signed_id` names, `None` when the token is not one of ours or
    /// the blob is gone.
    ///
    /// # Errors
    ///
    /// When the database refuses, or there is no signing secret.
    pub async fn find_signed(signed_id: &str) -> Result<Option<Self>> {
        let Some(id) = current()?.verify_blob(signed_id)? else {
            return Ok(None);
        };
        Ok(boxed(async move { Self::filter(Self::id.eq(Id::new(id))).first().await }).await?)
    }

    /// The path that serves this file, through [`routes`].
    ///
    /// # Errors
    ///
    /// Without a signing secret, or when [`routes`] is not mounted.
    pub fn url(&self, ctx: &AppContext) -> Result<String> {
        let signed_id = Service::of(ctx).sign_serve(*self.id.get())?;
        routes::blob_path(ctx, &signed_id, &self.filename)
    }

    /// The file's URL on the storage service itself, valid for `expires_in`.
    ///
    /// # Errors
    ///
    /// When the service cannot presign (the local, memory and null drivers).
    pub async fn service_url(&self, ctx: &AppContext, expires_in: Duration) -> Result<String> {
        let request = ctx
            .storage
            .presign_get(&path_of(&self.storage_key), expires_in)
            .await?;
        Ok(request.url())
    }

    /// Detaches the blob from everything, and removes it and its file.
    ///
    /// # Errors
    ///
    /// When the database refuses.
    pub async fn purge(self) -> Result<()> {
        boxed(self.remove()).await
    }

    async fn remove(self) -> Result<()> {
        let service = current()?;
        let id = self.id;
        let key = self.storage_key;
        orm::transaction(async |_| {
            Attachment::filter(Attachment::blob_id.eq(id))
                .delete_all()
                .await?;
            Self::filter(Self::id.eq(id)).delete_all().await?;
            Ok::<_, orm::Error>(())
        })
        .await?;
        service.delete_committed(vec![key]).await
    }
}

/// Deletes the blobs no attachment refers to and created more than
/// `older_than` ago (direct uploads that were never submitted), with their
/// files. Returns how many.
///
/// # Errors
///
/// When the database refuses.
pub async fn purge_unattached(older_than: Duration) -> Result<u64> {
    boxed(purge_older(older_than)).await
}

async fn purge_older(older_than: Duration) -> Result<u64> {
    let older_than = chrono::Duration::from_std(older_than)
        .map_err(|_| Error::string("the age is too large"))?;
    let before = orm::now()? - older_than;
    let service = current()?;
    let attached: HashSet<i64> = Attachment::query()
        .pluck(Attachment::blob_id)
        .await?
        .into_iter()
        .map(Id::into_inner)
        .collect();
    let stale = Blob::filter(Blob::created_at.lt(before)).all().await?;
    let mut purged = 0;
    for blob in stale {
        if attached.contains(blob.id.get()) {
            continue;
        }
        // It may have been attached since: look again, and never remove an
        // attachment. One made after this look is refused by the foreign key.
        let id = blob.id;
        let deleted = orm::transaction(async |_| {
            if Attachment::filter(Attachment::blob_id.eq(id))
                .exists()
                .await?
            {
                return Ok(0);
            }
            Blob::filter(Blob::id.eq(id)).delete_all().await
        })
        .await;
        match deleted {
            Ok(0) => {}
            Ok(_) => {
                purged += 1;
                service
                    .clone()
                    .delete_committed(vec![blob.storage_key])
                    .await?;
            }
            Err(error) => tracing::warn!(%error, "could not purge an unattached blob"),
        }
    }
    Ok(purged)
}

/// The work of one call behind a box. Unboxed, every query of it would be laid
/// out in the future of the handler that awaits it: large on the stack, and deep
/// enough that an app would need a higher `recursion_limit`.
fn boxed<'a, T>(work: impl Future<Output = T> + Send + 'a) -> BoxFuture<'a, T> {
    Box::pin(work)
}

/// The attachments of one name on one record.
struct Slot {
    record_type: &'static str,
    record_id: String,
    name: &'static str,
}

impl Slot {
    fn of<M: Keyed>(record: &M, name: &'static str) -> Self
    where
        M::Key: Display,
    {
        Self {
            record_type: M::TABLE,
            record_id: record.key().to_string(),
            name,
        }
    }

    fn query(&self) -> orm::Query<Attachment> {
        Attachment::filter(Attachment::record_type.eq(self.record_type))
            .filter(Attachment::record_id.eq(self.record_id.clone()))
            .filter(Attachment::name.eq(self.name))
    }

    async fn any(&self) -> Result<bool> {
        Ok(self.query().exists().await?)
    }

    async fn blobs(&self) -> Result<Vec<Blob>> {
        let ids: Vec<Id<Blob>> = self
            .query()
            .order(Attachment::id.asc())
            .pluck(Attachment::blob_id)
            .await?;
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut blobs = Blob::filter(Blob::id.in_list(ids.clone())).all().await?;
        blobs.sort_by_key(|blob| ids.iter().position(|id| *id == blob.id));
        Ok(blobs)
    }

    async fn resolve(attachable: Attachable) -> Result<Blob> {
        match attachable {
            Attachable::Upload(upload) => Blob::create_and_upload(upload).await,
            Attachable::Blob(blob) => Ok(blob),
            Attachable::SignedId(signed_id) => {
                let blob = Blob::find_signed(&signed_id)
                    .await?
                    .ok_or_else(|| Error::BadRequest("unknown upload".to_string()))?;
                current()?.verify_uploaded(&blob).await?;
                Ok(blob)
            }
        }
    }

    async fn attach_new(&self, attachable: Attachable, replace: bool) -> Result<Blob> {
        let uploaded = matches!(attachable, Attachable::Upload(_));
        let blob = Self::resolve(attachable).await?;
        if let Err(error) = self.attach(&blob, replace).await {
            if uploaded {
                // Nothing else can hold a blob made just now.
                if let Err(purge) = blob.purge().await {
                    tracing::warn!(error = %purge, "could not remove an unattached upload");
                }
            }
            return Err(error);
        }
        Ok(blob)
    }

    /// Attaches `blob`; with `replace`, in place of what was there.
    async fn attach(&self, blob: &Blob, replace: bool) -> Result<()> {
        let service = current()?;
        let blob_id = blob.id;
        let keys = orm::transaction(async |_| {
            let mut keys = Vec::new();
            if replace {
                let old: Vec<Attachment> = self.query().all().await?;
                if old.len() == 1 && old[0].blob_id == blob_id {
                    return Ok(keys);
                }
                keys = remove(old, Some(blob_id), &orm::Current::get()?).await?;
            }
            Attachment::new()
                .set(Attachment::name, self.name.to_string())
                .set(Attachment::record_type, self.record_type.to_string())
                .set(Attachment::record_id, self.record_id.clone())
                .set(Attachment::blob_id, blob_id)
                .create()
                .await?;
            Ok::<_, orm::Error>(keys)
        })
        .await?;
        service.delete_committed(keys).await
    }

    /// Removes the attachments; with `purge`, their blobs and files too.
    async fn clear(&self, purge: bool) -> Result<()> {
        let service = current()?;
        let keys = orm::transaction(async |_| {
            if purge {
                let old: Vec<Attachment> = self.query().all().await?;
                remove(old, None, &orm::Current::get()?).await
            } else {
                self.query().delete_all().await?;
                Ok(Vec::new())
            }
        })
        .await?;
        service.delete_committed(keys).await
    }
}

/// Deletes `attachments` and the blobs nothing else refers to (`keep` stays);
/// the keys of the files that are now unused.
async fn remove<E: orm::Primary>(
    attachments: Vec<Attachment>,
    keep: Option<Id<Blob>>,
    db: &E,
) -> orm::Result<Vec<String>> {
    if attachments.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<Id<Attachment>> = attachments.iter().map(|a| a.id).collect();
    Attachment::filter(Attachment::id.in_list(ids))
        .delete_all()
        .on(db)
        .await?;
    let mut blob_ids: Vec<Id<Blob>> = attachments
        .iter()
        .map(|a| a.blob_id)
        .filter(|id| Some(*id) != keep)
        .collect();
    blob_ids.sort_unstable_by_key(|id| *id.get());
    blob_ids.dedup();
    let shared: Vec<Id<Blob>> = Attachment::filter(Attachment::blob_id.in_list(blob_ids.clone()))
        .pluck(Attachment::blob_id)
        .on(db)
        .await?;
    blob_ids.retain(|id| !shared.contains(id));
    if blob_ids.is_empty() {
        return Ok(Vec::new());
    }
    let keys: Vec<String> = Blob::filter(Blob::id.in_list(blob_ids.clone()))
        .pluck(Blob::storage_key)
        .on(db)
        .await?;
    Blob::filter(Blob::id.in_list(blob_ids))
        .delete_all()
        .on(db)
        .await?;
    Ok(keys)
}

/// What `#[model]` calls when a record with attachments is destroyed: the rows go
/// in the delete's transaction, the files once it commits.
#[doc(hidden)]
pub async fn __purge_record<M: Keyed, E: Executor>(record: &M, db: &E) -> orm::Result<()>
where
    M::Key: Display,
{
    boxed(purge_record(M::TABLE, record.key().to_string(), db)).await
}

async fn purge_record<E: Executor>(
    record_type: &'static str,
    record_id: String,
    db: &E,
) -> orm::Result<()> {
    // A savepoint of the delete's transaction: an executor this can write on.
    let Some(savepoint) = db.__savepoint().await? else {
        return Err(orm::Error::Configuration(
            "attachments are purged inside the delete's transaction".to_string(),
        ));
    };
    let attachments = Attachment::filter(Attachment::record_type.eq(record_type))
        .filter(Attachment::record_id.eq(record_id))
        .all()
        .on(&savepoint)
        .await?;
    let keys = remove(attachments, None, &savepoint).await?;
    if !keys.is_empty() {
        let service = current().map_err(|e| orm::Error::Configuration(e.to_string()))?;
        // A test's transaction would never run the callback.
        if service.in_test {
            service.delete_later(keys);
        } else {
            savepoint.after_commit(move || service.delete_later(keys));
        }
    }
    savepoint.commit().await
}

/// A `has_one_attached`: `user.avatar()`.
#[derive(Debug)]
pub struct One<'a, M> {
    record: &'a M,
    name: &'static str,
}

/// A `has_many_attached`: `user.photos()`.
#[derive(Debug)]
pub struct Many<'a, M> {
    record: &'a M,
    name: &'static str,
}

impl<'a, M: Keyed> One<'a, M>
where
    M::Key: Display,
{
    #[doc(hidden)]
    pub const fn __new(record: &'a M, name: &'static str) -> Self {
        Self { record, name }
    }

    fn slot(&self) -> Slot {
        Slot::of(self.record, self.name)
    }

    /// Attaches a file in place of the current one, which is purged.
    ///
    /// # Errors
    ///
    /// When the storage service or the database refuses, or the signed id is
    /// not a finished upload.
    pub async fn attach(&self, attachable: impl Into<Attachable>) -> Result<Blob> {
        boxed(self.slot().attach_new(attachable.into(), true)).await
    }

    /// Whether a file is attached.
    ///
    /// # Errors
    ///
    /// When the database refuses.
    pub async fn attached(&self) -> Result<bool> {
        boxed(self.slot().any()).await
    }

    /// The attached blob.
    ///
    /// # Errors
    ///
    /// When the database refuses.
    pub async fn blob(&self) -> Result<Option<Blob>> {
        Ok(boxed(self.slot().blobs()).await?.pop())
    }

    /// The attached file's bytes.
    ///
    /// # Errors
    ///
    /// When the database or the storage service refuses.
    pub async fn download(&self) -> Result<Option<Bytes>> {
        match self.blob().await? {
            Some(blob) => Ok(Some(blob.download().await?)),
            None => Ok(None),
        }
    }

    /// The path that serves whatever is attached when it is requested, through
    /// [`routes`]; 404 when nothing is. Building it queries nothing.
    ///
    /// # Errors
    ///
    /// Without a signing secret, or when [`routes`] is not mounted.
    pub fn url(&self, ctx: &AppContext) -> Result<String> {
        let token =
            Service::of(ctx).sign_slot(M::TABLE, &self.record.key().to_string(), self.name)?;
        routes::attachment_path(ctx, &token)
    }

    /// Detaches the file, keeping the blob.
    ///
    /// # Errors
    ///
    /// When the database refuses.
    pub async fn detach(&self) -> Result<()> {
        boxed(self.slot().clear(false)).await
    }

    /// Detaches the file and removes it.
    ///
    /// # Errors
    ///
    /// When the database refuses.
    pub async fn purge(&self) -> Result<()> {
        boxed(self.slot().clear(true)).await
    }
}

impl<'a, M: Keyed> Many<'a, M>
where
    M::Key: Display,
{
    #[doc(hidden)]
    pub const fn __new(record: &'a M, name: &'static str) -> Self {
        Self { record, name }
    }

    fn slot(&self) -> Slot {
        Slot::of(self.record, self.name)
    }

    /// Attaches one more file.
    ///
    /// # Errors
    ///
    /// When the storage service or the database refuses, or the signed id is
    /// not a finished upload.
    pub async fn attach(&self, attachable: impl Into<Attachable>) -> Result<Blob> {
        boxed(self.slot().attach_new(attachable.into(), false)).await
    }

    /// Whether any file is attached.
    ///
    /// # Errors
    ///
    /// When the database refuses.
    pub async fn attached(&self) -> Result<bool> {
        boxed(self.slot().any()).await
    }

    /// The attached blobs, oldest first.
    ///
    /// # Errors
    ///
    /// When the database refuses.
    pub async fn blobs(&self) -> Result<Vec<Blob>> {
        boxed(self.slot().blobs()).await
    }

    /// Detaches every file, keeping the blobs.
    ///
    /// # Errors
    ///
    /// When the database refuses.
    pub async fn detach(&self) -> Result<()> {
        boxed(self.slot().clear(false)).await
    }

    /// Detaches every file and removes them.
    ///
    /// # Errors
    ///
    /// When the database refuses.
    pub async fn purge(&self) -> Result<()> {
        boxed(self.slot().clear(true)).await
    }
}
