//! Encrypted attributes (Rails `encrypts :email`, deterministic or not; D908).
//!
//! The column is `text` and holds a JSON message `{"p": <ciphertext>, "h": {"iv": .., "at": ..}}`
//! (all base64), as Rails' `ActiveRecord::Encryption::Message`. The cipher is AES-256-GCM.
//!
//! * **Non-deterministic** (the default): a random 96-bit IV per write, so the same plaintext
//!   encrypts differently every time and cannot be queried by equality.
//! * **Deterministic** (`DETERMINISTIC = true`): the IV is `HMAC-SHA256(deterministic_key,
//!   plaintext)` truncated to 96 bits, so equal plaintexts give equal ciphertext and
//!   `Model::filter(Col::email.eq(Encrypted::new("a@b.c")))` finds the row (Rails'
//!   `ExtendedDeterministicQueries`).
//!
//! The keys come from your own config (`ctx.settings::<EncryptionConfig>()`), not from this
//! crate: [`EncryptionConfig`] is a `serde` struct for the `settings:` block, and an
//! [`Encryptor`] is built from it once at boot. A [`Scheme`] names the encryptor and whether the
//! attribute is deterministic; the model field is `Option<Encrypted<MyScheme>>`.
//!
//! ```ignore
//! static ENC: OnceLock<Encryptor> = OnceLock::new();
//! pub fn install(cfg: &EncryptionConfig) -> Result<()> { /* ENC.set(Encryptor::new(cfg)?) */ }
//!
//! struct EmailScheme;
//! impl Scheme for EmailScheme {
//!     const DETERMINISTIC: bool = true;
//!     fn encryptor() -> &'static Encryptor { ENC.get().expect("installed in after_context") }
//! }
//! // model field: email: Option<Encrypted<EmailScheme>>
//! ```
//!
//! Divergences from Rails: keys are derived with HKDF-SHA256 (Rails: PBKDF2-HMAC-SHA1), and the
//! message serializer is JSON only. The primitives live in [`crate::crypto`].

use serde::Deserialize;
use std::marker::PhantomData;

use crate::ast::Node;
use crate::crypto::{ContentEncryptor, JsonSerializer, Key, Res, TextEncryptor, Zlib};
pub use crate::crypto::{EncryptionError, ErrorKind};
use crate::driver::Row;
use crate::error::{Error, Result};
use crate::expr::{Fragment, IntoExpr, Operand, Present, Value};
use crate::types::{Bind, LogicalType, NotNull, SqlType};

/// One key or several (the first encrypts, every one decrypts), as Rails' `primary_key`.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    /// A single key.
    One(String),
    /// A list: the first is the current key, the rest are retired keys still readable.
    Many(Vec<String>),
}

impl OneOrMany {
    fn list(&self) -> Vec<&str> {
        match self {
            Self::One(k) => vec![k.as_str()],
            Self::Many(ks) => ks.iter().map(String::as_str).collect(),
        }
    }
}

fn default_true() -> bool {
    true
}

/// The `active_record_encryption` settings (Rails `config.active_record.encryption`).
#[derive(Debug, Clone, Deserialize)]
pub struct EncryptionConfig {
    /// Key material for non-deterministic attributes.
    pub primary_key: OneOrMany,
    /// Key material for deterministic attributes.
    pub deterministic_key: OneOrMany,
    /// Salt for key derivation.
    pub key_derivation_salt: String,
    /// Read a column that holds plain text (a column encrypted after the fact).
    #[serde(default)]
    pub support_unencrypted_data: bool,
    /// Compress payloads over 140 bytes (`config.compress`).
    #[serde(default = "default_true")]
    pub compress: bool,
}

/// A built key set: derives 256-bit keys, encrypts and decrypts messages.
pub struct Encryptor {
    primary: Vec<Key>,
    deterministic: Vec<Key>,
    support_unencrypted: bool,
    content: ContentEncryptor<Zlib>,
}

fn derive(secret: &str, salt: &str) -> Res<Key> {
    if secret.is_empty() {
        return Err(EncryptionError::new("encryption key must not be empty"));
    }
    Ok(Key::derive_from(secret, salt))
}

impl Encryptor {
    /// Derive the keys from the config. An empty key is an error.
    pub fn new(config: &EncryptionConfig) -> Res<Self> {
        let keys = |m: &OneOrMany| -> Res<Vec<Key>> {
            m.list()
                .into_iter()
                .map(|k| derive(k, &config.key_derivation_salt))
                .collect()
        };
        Ok(Self {
            primary: keys(&config.primary_key)?,
            deterministic: keys(&config.deterministic_key)?,
            support_unencrypted: config.support_unencrypted_data,
            content: ContentEncryptor::new(config.compress),
        })
    }

    fn keys(&self, deterministic: bool) -> &[Key] {
        if deterministic {
            &self.deterministic
        } else {
            &self.primary
        }
    }

    /// Encrypt `plaintext`. A deterministic encryption of equal text is equal.
    pub fn encrypt(&self, plaintext: &str, deterministic: bool) -> Res<String> {
        let key = self
            .keys(deterministic)
            .first()
            .ok_or_else(|| EncryptionError::new("no key configured"))?;
        self.content
            .encrypt(plaintext.as_bytes(), key, deterministic)
    }

    /// Whether plain text in the column is read as is (`support_unencrypted_data`).
    pub fn supports_unencrypted(&self) -> bool {
        self.support_unencrypted
    }

    /// Whether `stored` is an encrypted message (Rails `encrypted?`).
    pub fn is_encrypted(&self, stored: &str) -> bool {
        self.content.is_encrypted(stored)
    }

    /// Decrypt a stored message, trying the current key then the retired ones. With
    /// `support_unencrypted_data`, text that is not a message is returned as is.
    pub fn decrypt(&self, stored: &str, deterministic: bool) -> Res<String> {
        if JsonSerializer::load(stored).is_err() {
            return if self.support_unencrypted {
                Ok(stored.to_owned())
            } else {
                Err(EncryptionError::of(
                    ErrorKind::Decryption,
                    "value is not an encrypted message",
                ))
            };
        }
        let clear = self.content.decrypt(stored, self.keys(deterministic))?;
        String::from_utf8(clear)
            .map_err(|_| EncryptionError::of(ErrorKind::Decryption, "decrypted value is not UTF-8"))
    }
}

/// A scheme the data may still be stored under (Rails `previous:`): tried when decrypting, and
/// queried alongside the current one (`ExtendedDeterministicQueries`).
#[derive(Clone, Copy)]
pub struct Previous {
    /// The key set of that scheme.
    pub encryptor: fn() -> &'static Encryptor,
    /// Whether it was deterministic.
    pub deterministic: bool,
    /// Whether it stored the lowercased value.
    pub downcase: bool,
}

/// Which keys an attribute uses and whether it is queryable by equality.
pub trait Scheme: Send + Sync + 'static {
    /// `encrypts :email, deterministic: true`.
    const DETERMINISTIC: bool = false;
    /// `encrypts :email, downcase: true`: the value is lowercased before it is encrypted.
    const DOWNCASE: bool = false;
    /// `encrypts :email, previous: [..]`.
    fn previous() -> &'static [Previous] {
        &[]
    }
    /// The key set, built once at boot from the app's config.
    fn encryptor() -> &'static Encryptor;
}

/// A `text` column holding an encrypted string. The model field is `Option<Encrypted<S>>`; the
/// plaintext is `.0`.
pub struct Encrypted<S: Scheme>(pub String, PhantomData<S>, Option<String>);

impl<S: Scheme> Encrypted<S> {
    /// Wrap plaintext for a write or an equality filter.
    pub fn new(plaintext: impl Into<String>) -> Self {
        Self(plaintext.into(), PhantomData, None)
    }

    /// The text stored for `plaintext` under the current scheme (Rails `ciphertext_for`).
    pub fn ciphertext_for(plaintext: &str) -> Res<String> {
        let clear = if S::DOWNCASE {
            plaintext.to_lowercase()
        } else {
            plaintext.to_owned()
        };
        S::encryptor().encrypt(&clear, S::DETERMINISTIC)
    }

    /// Whether `stored` is an encrypted message (Rails `encrypted_attribute?` on the raw value).
    pub fn is_encrypted(stored: &str) -> bool {
        S::encryptor().is_encrypted(stored)
    }

    /// The plaintext of `stored`: the current scheme first, then each previous one.
    pub fn decrypt_text(stored: &str) -> Res<String> {
        let current = S::encryptor().decrypt(stored, S::DETERMINISTIC);
        if current.is_ok() {
            return current;
        }
        for prev in S::previous() {
            if let Ok(clear) = (prev.encryptor)().decrypt(stored, prev.deterministic) {
                return Ok(clear);
            }
        }
        current
    }

    /// Every value `plaintext` may be stored as: under the current scheme and each previous
    /// deterministic one, plus the plain text when unencrypted data is supported. Use with
    /// `in_list` (Rails `ExtendedDeterministicQueries`).
    pub fn candidates(plaintext: &str) -> Vec<Self> {
        let mut out = Vec::new();
        let mut push = |text: String| {
            if !out.iter().any(|e: &Self| e.2.as_deref() == Some(&text)) {
                let mut e = Self::new(plaintext);
                e.2 = Some(text);
                out.push(e);
            }
        };
        if let Ok(t) = Self::ciphertext_for(plaintext) {
            push(t);
        }
        for prev in S::previous().iter().filter(|p| p.deterministic) {
            let clear = if prev.downcase {
                plaintext.to_lowercase()
            } else {
                plaintext.to_owned()
            };
            if let Ok(t) = (prev.encryptor)().encrypt(&clear, true) {
                push(t);
            }
        }
        if S::encryptor().supports_unencrypted() {
            push(plaintext.to_owned());
        }
        out
    }
}

impl<S: Scheme> Clone for Encrypted<S> {
    fn clone(&self) -> Self {
        let mut c = Self::new(self.0.clone());
        c.2.clone_from(&self.2);
        c
    }
}

impl<S: Scheme> std::fmt::Debug for Encrypted<S> {
    /// The plaintext is not printed (Rails' `filter_attributes` for encrypted columns).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Encrypted([FILTERED])")
    }
}

impl<S: Scheme> PartialEq for Encrypted<S> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<S: Scheme> SqlType for Encrypted<S> {
    const LOGICAL: LogicalType = LogicalType::Text;
    const ENCRYPTION: Option<crate::types::EncryptedColumn> = Some(crate::types::EncryptedColumn {
        deterministic: S::DETERMINISTIC,
        downcase: S::DOWNCASE,
        open: |stored| Encrypted::<S>::decrypt_text(stored).ok(),
    });
    fn to_bind(&self) -> Bind {
        if let Some(text) = &self.2 {
            return Bind::Text(text.clone());
        }
        match Self::ciphertext_for(&self.0) {
            Ok(text) => Bind::Text(text),
            // Unreachable for a valid key (AES-GCM only refuses inputs over 2^36 bytes); a NULL
            // would silently lose the value, so an unencryptable one binds as an invalid message.
            Err(_) => Bind::Text(String::new()),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_string(index)? {
            None => Ok(None),
            Some(text) => Self::decrypt_text(&text)
                .map(|p| Some(Self::new(p)))
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Text(text) => Self::decrypt_text(text).ok().map(Self::new),
            _ => None,
        }
    }
}

impl<X, S: Scheme> Operand<X, Self> for Encrypted<S>
where
    X: IntoExpr<Type = Self>,
{
    type Out = X::Scope;
    type Null = NotNull;
    fn operand_node(self) -> Fragment {
        Fragment(Node::Bind(self.to_bind()))
    }
}

impl<X, S: Scheme> Value<X, Self> for Encrypted<S> {
    fn into_bind(self) -> Bind {
        self.to_bind()
    }
}

impl<X, T, S: Scheme> Present<X, T> for Encrypted<S> {}

// ---- record-level API (Rails `encrypt` / `decrypt` / `ciphertext_for` on a record) --------------

/// What a record does with its encrypted columns beyond reading and writing them.
pub trait EncryptedRecord: crate::model::Keyed + crate::model::Writable {
    /// The text stored for the current value of `attribute` (Rails `ciphertext_for`); `None` when
    /// the column is not encrypted or holds NULL. A non-deterministic value seals afresh.
    #[must_use]
    fn ciphertext_for(&self, attribute: &str) -> Option<String> {
        let column = Self::COLUMNS
            .iter()
            .find(|c| c.name == attribute && c.encryption.is_some())?;
        match crate::model::bind_of(self, column.name)? {
            Bind::Text(text) => Some(text),
            _ => None,
        }
    }

    /// Rewrite every encrypted column of this row as ciphertext, without callbacks or validation
    /// (Rails `encrypt`: `update_columns`). Rows already encrypted are sealed again.
    fn encrypt<E>(
        &self,
        db: &E,
    ) -> impl std::future::Future<Output = crate::error::Result<Self>> + Send
    where
        E: crate::exec::Executor + crate::exec::Suits<Self::Write>,
    {
        async move { crate::write::rewrite_encrypted(self, false, db).await }
    }

    /// Rewrite every encrypted column of this row as plaintext (Rails `decrypt`).
    fn decrypt<E>(
        &self,
        db: &E,
    ) -> impl std::future::Future<Output = crate::error::Result<Self>> + Send
    where
        E: crate::exec::Executor + crate::exec::Suits<Self::Write>,
    {
        async move { crate::write::rewrite_encrypted(self, true, db).await }
    }
}

impl<M: crate::model::Keyed + crate::model::Writable> EncryptedRecord for M {}
