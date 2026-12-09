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
use std::sync::Arc;

use crate::ast::Node;
use crate::crypto::{ContentEncryptor, JsonSerializer, Res, TextEncryptor, Zlib};
pub use crate::crypto::{EncryptionError, ErrorKind};
use crate::driver::Row;
use crate::encryption_context;
use crate::error::{Error, Result};
use crate::expr::{Fragment, IntoExpr, Operand, Present, Value};
use crate::key_provider::{self, DerivedSecretKeyProvider, DeterministicKeyProvider, KeyProvider};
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

/// A built key set: key providers for both modes, encrypts and decrypts messages.
pub struct Encryptor {
    primary: Arc<dyn KeyProvider>,
    deterministic: Arc<dyn KeyProvider>,
    support_unencrypted: bool,
    content: ContentEncryptor<Zlib>,
}

fn check(secret: &str) -> Res<()> {
    if secret.is_empty() {
        return Err(EncryptionError::new("encryption key must not be empty"));
    }
    Ok(())
}

impl Encryptor {
    /// Derive the keys from the config. An empty key is an error, and so are several
    /// deterministic keys (they cannot be rotated).
    pub fn new(config: &EncryptionConfig) -> Res<Self> {
        let list = |m: &OneOrMany| -> Res<Vec<String>> {
            let keys: Vec<String> = m.list().into_iter().map(str::to_owned).collect();
            keys.iter().try_for_each(|k| check(k))?;
            Ok(keys)
        };
        let primary = list(&config.primary_key)?;
        let deterministic = list(&config.deterministic_key)?;
        let salt = &config.key_derivation_salt;
        Ok(Self::with_providers(
            DerivedSecretKeyProvider::new(&primary, salt),
            DeterministicKeyProvider::new(&deterministic, salt)?,
            config.support_unencrypted_data,
            config.compress,
        ))
    }

    /// Build from key providers (envelope encryption, a KMS-backed provider, ...).
    pub fn with_providers(
        primary: impl KeyProvider + 'static,
        deterministic: impl KeyProvider + 'static,
        support_unencrypted: bool,
        compress: bool,
    ) -> Self {
        Self {
            primary: Arc::new(primary),
            deterministic: Arc::new(deterministic),
            support_unencrypted,
            content: ContentEncryptor::new(compress),
        }
    }

    /// The provider in force: the attribute's own, else (random attributes) the context's, else
    /// the configured one.
    pub(crate) fn provider<'a>(
        &'a self,
        deterministic: bool,
        own: Option<&'a dyn KeyProvider>,
        ctx: &'a encryption_context::EncryptionContext,
    ) -> &'a dyn KeyProvider {
        if let Some(p) = own {
            return p;
        }
        if deterministic {
            return self.deterministic.as_ref();
        }
        ctx.provider().map_or(self.primary.as_ref(), |p| p.as_ref())
    }

    /// Encrypt `plaintext`. A deterministic encryption of equal text is equal.
    pub fn encrypt(&self, plaintext: &str, deterministic: bool) -> Res<String> {
        self.encrypt_via(plaintext, deterministic, None)
    }

    /// [`encrypt`](Self::encrypt) with the attribute's own key provider (`encrypts :x,
    /// key_provider: ..` or `key: ..`).
    pub fn encrypt_via(
        &self,
        plaintext: &str,
        deterministic: bool,
        own: Option<&dyn KeyProvider>,
    ) -> Res<String> {
        let ctx = encryption_context::current();
        if ctx.current_mode() == encryption_context::Mode::Null {
            return Ok(plaintext.to_owned());
        }
        let provider = self.provider(deterministic, own, &ctx);
        key_provider::encrypt_with(&self.content, provider, plaintext.as_bytes(), deterministic)
    }

    pub fn content(&self) -> &ContentEncryptor<Zlib> {
        &self.content
    }

    pub(crate) fn supports_unencrypted(&self) -> bool {
        self.support_unencrypted
    }

    /// Whether `stored` is an encrypted message (Rails `encrypted?`).
    pub fn is_encrypted(&self, stored: &str) -> bool {
        self.content.is_encrypted(stored)
    }

    /// Decrypt a stored message, trying the current key then the retired ones. With
    /// `support_unencrypted_data`, text that is not a message is returned as is.
    pub fn decrypt(&self, stored: &str, deterministic: bool) -> Res<String> {
        self.decrypt_via(stored, deterministic, None)
    }

    /// [`decrypt`](Self::decrypt) with the attribute's own key provider.
    pub fn decrypt_via(
        &self,
        stored: &str,
        deterministic: bool,
        own: Option<&dyn KeyProvider>,
    ) -> Res<String> {
        self.decrypt_scheme(stored, deterministic, own, None)
    }

    /// [`decrypt_via`](Self::decrypt_via) with the attribute's own `support_unencrypted_data`
    /// (`Some(b)` overrides the configured value for this attribute).
    pub fn decrypt_scheme(
        &self,
        stored: &str,
        deterministic: bool,
        own: Option<&dyn KeyProvider>,
        support_unencrypted: Option<bool>,
    ) -> Res<String> {
        let plain_ok = support_unencrypted.unwrap_or(self.support_unencrypted);
        let ctx = encryption_context::current();
        if ctx.current_mode() != encryption_context::Mode::Normal {
            return Ok(stored.to_owned());
        }
        if JsonSerializer::load(stored).is_err() {
            return if plain_ok {
                Ok(stored.to_owned())
            } else {
                Err(EncryptionError::of(
                    ErrorKind::Decryption,
                    "value is not an encrypted message",
                ))
            };
        }
        let provider = self.provider(deterministic, own, &ctx);
        let clear = key_provider::decrypt_with(&self.content, provider, stored)?;
        String::from_utf8(clear)
            .map_err(|_| EncryptionError::of(ErrorKind::Decryption, "decrypted value is not UTF-8"))
    }
}

/// Which keys an attribute uses and whether it is queryable by equality.
pub trait Scheme: Send + Sync + 'static {
    /// `encrypts :email, deterministic: true`.
    const DETERMINISTIC: bool = false;
    /// The key set, built once at boot from the app's config.
    fn encryptor() -> &'static Encryptor;
    /// This attribute's own key provider (`encrypts :x, key_provider: ..` or `key: ..`); it wins
    /// over the context's and the configured ones.
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        None
    }
    /// `encrypts :name, downcase: true`: the value is lowercased before it is encrypted, so a
    /// deterministic column matches regardless of case.
    const DOWNCASE: bool = false;
    /// `encrypts :name, support_unencrypted_data: true | false`: overrides the configured value
    /// for this attribute (`None` follows the configuration).
    const SUPPORT_UNENCRYPTED: Option<bool> = None;
}

/// A `text` column holding an encrypted string. The model field is `Option<Encrypted<S>>`; the
/// plaintext is `.0`.
pub struct Encrypted<S: Scheme>(pub String, PhantomData<S>);

impl<S: Scheme> Encrypted<S> {
    /// Wrap plaintext for a write or an equality filter.
    pub fn new(plaintext: impl Into<String>) -> Self {
        Self(plaintext.into(), PhantomData)
    }
}

impl<S: Scheme> Clone for Encrypted<S> {
    fn clone(&self) -> Self {
        Self::new(self.0.clone())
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
    fn to_bind(&self) -> Bind {
        let lowered;
        let clear = if S::DOWNCASE {
            lowered = self.0.to_lowercase();
            lowered.as_str()
        } else {
            self.0.as_str()
        };
        match S::encryptor().encrypt_via(clear, S::DETERMINISTIC, S::key_provider()) {
            Ok(text) => Bind::Text(text),
            // Unreachable for a valid key (AES-GCM only refuses inputs over 2^36 bytes); a NULL
            // would silently lose the value, so an unencryptable one binds as an invalid message.
            Err(_) => Bind::Text(String::new()),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_string(index)? {
            None => Ok(None),
            Some(text) => S::encryptor()
                .decrypt_scheme(
                    &text,
                    S::DETERMINISTIC,
                    S::key_provider(),
                    S::SUPPORT_UNENCRYPTED,
                )
                .map(|p| Some(Self::new(p)))
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Text(text) => S::encryptor()
                .decrypt_scheme(
                    text,
                    S::DETERMINISTIC,
                    S::key_provider(),
                    S::SUPPORT_UNENCRYPTED,
                )
                .ok()
                .map(Self::new),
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
