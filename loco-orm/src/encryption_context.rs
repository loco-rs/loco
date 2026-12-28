//! The encryption context (Rails `ActiveRecord::Encryption.with_encryption_context`,
//! `without_encryption`, `protecting_encrypted_data`).
//!
//! A context overrides, for the duration of one scope, how encrypted attributes are read and
//! written: a different key provider, no encryption at all, or *protected* mode (values are
//! encrypted but never decrypted, and writing an encrypted attribute is refused).
//!
//! The scope is a tokio task-local, so it follows the `.await`s of the future it wraps and is
//! restored when that future finishes, errors, or panics. It does not cross
//! `tokio::spawn`, as Rails' context does not cross threads. Nested scopes merge: an inner
//! scope overrides only the properties it sets.
//!
//! ```
//! # use loco_orm::prelude::*; #[model] struct Post { id: Id<Post> } #[model] struct Book { id: Id<Book>, name: String }
//! # fn main() {} async fn run(db: Db) -> Result<()> {
//! let posts = loco_orm::encryption_context::without_encryption(async { Post::all().on(&db).await }).await;
//! loco_orm::encryption_context::protecting_encrypted_data(async { Book::find_by(Book::name.eq("Dune")).on(&db).await }).await;
//! # Ok(()) }
//! ```

use std::sync::Arc;

use crate::crypto::{EncryptionError, ErrorKind, Res};
use crate::key_provider::KeyProvider;

/// How stored values are treated inside a scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    /// Encrypt on write, decrypt on read.
    #[default]
    Normal,
    /// Pass values through both ways (Rails `NullEncryptor`): reads see the stored ciphertext.
    Null,
    /// Encrypt on write (so deterministic columns can be queried), return stored text unread,
    /// and refuse writes to encrypted attributes (Rails `EncryptingOnlyEncryptor` with
    /// `frozen_encryption`).
    Protected,
}

/// The properties a scope overrides. Unset properties keep the enclosing scope's value.
#[derive(Clone, Default)]
pub struct EncryptionContext {
    mode: Option<Mode>,
    frozen: Option<bool>,
    key_provider: Option<Arc<dyn KeyProvider>>,
}

impl std::fmt::Debug for EncryptionContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EncryptionContext")
            .field("mode", &self.mode)
            .field("frozen", &self.frozen)
            .field("key_provider", &self.key_provider.is_some())
            .finish()
    }
}

impl EncryptionContext {
    /// A context that overrides nothing.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Override the encryptor (`encryptor: NullEncryptor.new` is [`Mode::Null`]).
    #[must_use]
    pub const fn mode(mut self, mode: Mode) -> Self {
        self.mode = Some(mode);
        self
    }

    /// `frozen_encryption: true`: a record that changes an encrypted attribute is invalid
    /// ("can't be modified because it is encrypted"), and `encrypt`/`decrypt` refuse. The
    /// protected [`Mode`] is frozen unless this says otherwise.
    #[must_use]
    pub const fn frozen_encryption(mut self, frozen: bool) -> Self {
        self.frozen = Some(frozen);
        self
    }

    /// Override the key provider of attributes that set none themselves and are not
    /// deterministic (Rails `key_provider:`).
    #[must_use]
    pub fn key_provider(mut self, provider: impl KeyProvider + 'static) -> Self {
        self.key_provider = Some(Arc::new(provider));
        self
    }

    fn over(&self, outer: &Self) -> Self {
        Self {
            mode: self.mode.or(outer.mode),
            frozen: self.frozen.or(outer.frozen),
            key_provider: self
                .key_provider
                .clone()
                .or_else(|| outer.key_provider.clone()),
        }
    }

    /// The mode in effect.
    #[must_use]
    pub fn current_mode(&self) -> Mode {
        self.mode.unwrap_or_default()
    }

    /// Whether encrypted attributes may not be modified (Rails `frozen_encryption?`).
    #[must_use]
    pub fn frozen(&self) -> bool {
        self.frozen
            .unwrap_or_else(|| self.current_mode() == Mode::Protected)
    }

    pub(crate) fn provider(&self) -> Option<&Arc<dyn KeyProvider>> {
        self.key_provider.as_ref()
    }
}

tokio::task_local! {
    static CURRENT: EncryptionContext;
}

/// The context in effect (the default one outside every scope).
#[must_use]
pub fn current() -> EncryptionContext {
    CURRENT.try_with(Clone::clone).unwrap_or_default()
}

/// The mode in effect, without a copy of the context.
pub(crate) fn mode() -> Mode {
    CURRENT
        .try_with(EncryptionContext::current_mode)
        .unwrap_or_default()
}

fn merged(ctx: &EncryptionContext) -> EncryptionContext {
    ctx.over(&current())
}

/// Run `future` with `ctx` layered over the current context.
pub async fn with_encryption_context<F: IntoFuture>(
    ctx: EncryptionContext,
    future: F,
) -> F::Output {
    // What the statement does before its first await is in the context too.
    CURRENT.scope(merged(&ctx), async { future.await }).await
}

/// [`with_encryption_context`] for synchronous code.
// The context is taken by value like `with_encryption_context`, so the two read alike at a call site.
#[allow(clippy::needless_pass_by_value)]
pub fn with_encryption_context_sync<R>(ctx: EncryptionContext, f: impl FnOnce() -> R) -> R {
    CURRENT.sync_scope(merged(&ctx), f)
}

/// Run `future` without encrypting or decrypting (Rails `without_encryption`).
pub async fn without_encryption<F: IntoFuture>(future: F) -> F::Output {
    with_encryption_context(EncryptionContext::new().mode(Mode::Null), future).await
}

/// [`without_encryption`] for synchronous code.
pub fn without_encryption_sync<R>(f: impl FnOnce() -> R) -> R {
    with_encryption_context_sync(EncryptionContext::new().mode(Mode::Null), f)
}

/// Run `future` in protected mode (Rails `protecting_encrypted_data`).
pub async fn protecting_encrypted_data<F: IntoFuture>(future: F) -> F::Output {
    with_encryption_context(EncryptionContext::new().mode(Mode::Protected), future).await
}

/// [`protecting_encrypted_data`] for synchronous code.
pub fn protecting_encrypted_data_sync<R>(f: impl FnOnce() -> R) -> R {
    with_encryption_context_sync(EncryptionContext::new().mode(Mode::Protected), f)
}

/// `Configuration` error in protected mode: call it before writing an encrypted attribute, or
/// before an explicit `encrypt`/`decrypt` of a record (Rails: the `validate_encryption_allowed`
/// validation, and the `frozen_encryption` check of `encrypt`/`decrypt`).
pub fn ensure_writable() -> Res<()> {
    if CURRENT
        .try_with(EncryptionContext::frozen)
        .unwrap_or_default()
    {
        return Err(EncryptionError::of(
            ErrorKind::Configuration,
            "can't modify encrypted data in protected mode",
        ));
    }
    Ok(())
}
