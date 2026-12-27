//! Encrypted attributes (Rails `encrypts :email`, deterministic or not).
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
//! ```
//! # use loco_orm::prelude::*; use loco_orm::encryption::*; use std::sync::OnceLock;
//! static ENC: OnceLock<Encryptor> = OnceLock::new();
//! pub fn install(cfg: &EncryptionConfig) -> Result<(), EncryptionError> { let _ = ENC.set(Encryptor::new(cfg)?); Ok(()) }
//!
//! struct EmailScheme;
//! impl Scheme for EmailScheme {
//!     const DETERMINISTIC: bool = true;
//!     fn encryptor() -> &'static Encryptor { ENC.get().expect("installed in after_context") }
//! }
//! // model field: email: Option<Encrypted<EmailScheme>>
//! ```
//!
//! Keys are derived as Rails does (PBKDF2-HMAC, 2^16 iterations; SHA-256 as `load_defaults` 7.1+, SHA-1 selectable). The
//! message serializer is JSON only. The primitives live in [`crate::crypto`].

use serde::Deserialize;
use std::borrow::Cow;
use std::marker::PhantomData;
use std::sync::Arc;

use crate::ast::Node;
use crate::crypto::{ContentCodec, ContentEncryptor, JsonSerializer, Res, Zlib};
pub use crate::crypto::{EncryptionError, ErrorKind};
use crate::driver::Row;
use crate::encryption_context;
use crate::error::{Error, Result};
use crate::expr::bind_operand;
use crate::expr::{Fragment, IntoExpr, Operand, Present, Value};
use crate::key_provider::{self, DerivedSecretKeyProvider, DeterministicKeyProvider, KeyProvider};
use crate::once_map::OnceMap;
use crate::types::{Bind, LogicalType, NotNull, SqlType};

/// One key or several, oldest first (the last encrypts, every one decrypts), as Rails'
/// `primary_key`.
#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub enum OneOrMany {
    /// A single key.
    One(String),
    /// A list in the order the keys were added: the last is the current key, which encrypts;
    /// the ones before it are retired and only decrypt.
    Many(Vec<String>),
}

/// How many keys, never one of them.
impl std::fmt::Debug for OneOrMany {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} keys", self.list().len())
    }
}

impl OneOrMany {
    fn list(&self) -> Vec<&str> {
        match self {
            Self::One(k) => vec![k.as_str()],
            Self::Many(ks) => ks.iter().map(String::as_str).collect(),
        }
    }
}

const fn default_true() -> bool {
    true
}

/// The `active_record_encryption` settings (Rails `config.active_record.encryption`).
#[derive(Clone, Deserialize)]
pub struct EncryptionConfig {
    /// Key material for non-deterministic attributes. To rotate, append the new key: the last
    /// one encrypts.
    pub primary_key: OneOrMany,
    /// Key material for deterministic attributes. Exactly one key: it cannot be rotated.
    pub deterministic_key: OneOrMany,
    /// Salt for key derivation.
    pub key_derivation_salt: String,
    /// Read a column that holds plain text (a column encrypted after the fact).
    #[serde(default)]
    pub support_unencrypted_data: bool,
    /// `eq` and `in_list` on a deterministic column match every form the value may be stored as: the current
    /// ciphertext, that of each previous scheme, and the clear text when supported (`config.extend_queries`).
    #[serde(default)]
    pub extend_queries: bool,
    /// Compress payloads over 140 bytes (`config.compress`).
    #[serde(default = "default_true")]
    pub compress: bool,
    /// The digest keys are derived with (`config.hash_digest_class`): `sha256` unless set, as a
    /// new Rails application (`load_defaults 7.1`); `sha1` reads data of an application that kept
    /// Rails' bare default.
    #[serde(default = "default_digest")]
    pub hash_digest_class: crate::crypto::Digest,
}

/// Without the keys and the salt.
impl std::fmt::Debug for EncryptionConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EncryptionConfig")
            .field("primary_key", &self.primary_key)
            .field("deterministic_key", &self.deterministic_key)
            .field("support_unencrypted_data", &self.support_unencrypted_data)
            .field("extend_queries", &self.extend_queries)
            .field("compress", &self.compress)
            .field("hash_digest_class", &self.hash_digest_class)
            .finish_non_exhaustive()
    }
}

const fn default_digest() -> crate::crypto::Digest {
    crate::crypto::Digest::Sha256
}

/// A built key set: key providers for both modes, encrypts and decrypts messages.
pub struct Encryptor {
    primary: Arc<dyn KeyProvider>,
    deterministic: Arc<dyn KeyProvider>,
    support_unencrypted: bool,
    extend_queries: bool,
    content: ContentEncryptor<Zlib>,
    /// A content encryptor with another compressor ([`Encryptor::with_compressor`]).
    custom: Option<Arc<dyn ContentCodec + Send + Sync>>,
}

fn check(secret: &str) -> Res<()> {
    if secret.is_empty() {
        return Err(EncryptionError::new("encryption key must not be empty"));
    }
    Ok(())
}

impl Encryptor {
    /// Derive the keys from the config. The last primary key encrypts. An empty key or an empty
    /// list is an error, and so are several deterministic keys (they cannot be rotated).
    pub fn new(config: &EncryptionConfig) -> Res<Self> {
        let list = |m: &OneOrMany| -> Res<Vec<String>> {
            let keys: Vec<String> = m.list().into_iter().map(str::to_owned).collect();
            if keys.is_empty() {
                return Err(EncryptionError::of(
                    ErrorKind::Configuration,
                    "a list of encryption keys must not be empty",
                ));
            }
            keys.iter().try_for_each(|k| check(k))?;
            Ok(keys)
        };
        let primary = list(&config.primary_key)?;
        let deterministic = list(&config.deterministic_key)?;
        let salt = &config.key_derivation_salt;
        Ok(Self::with_providers(
            DerivedSecretKeyProvider::with_digest(&primary, salt, config.hash_digest_class),
            DeterministicKeyProvider::with_digest(&deterministic, salt, config.hash_digest_class)?,
            config.support_unencrypted_data,
            config.compress,
        )
        .extend_queries(config.extend_queries))
    }

    /// Whether a query matches every stored form of a deterministic value
    /// ([`EncryptionConfig::extend_queries`]).
    #[must_use]
    pub const fn extend_queries(mut self, extend: bool) -> Self {
        self.extend_queries = extend;
        self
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
            extend_queries: false,
            content: ContentEncryptor::new(compress),
            custom: None,
        }
    }

    /// Compress payloads over the threshold with `C` instead of zlib (Rails `encrypts :name,
    /// compressor: C`; `compress` as configured).
    ///
    /// # Panics
    /// When `C` is not zlib and `compress` is `false`: Rails refuses `compress: false` together with a
    /// `compressor:` (see [`Encryptor::try_with_compressor`] for the error).
    #[must_use]
    #[allow(clippy::panic, reason = "panicking form; a config bug")]
    pub fn with_compressor<C: crate::crypto::Compressor + Send + Sync + 'static>(
        self,
        compress: bool,
    ) -> Self {
        self.try_with_compressor::<C>(compress)
            .unwrap_or_else(|e| panic!("{e}"))
    }

    /// [`Encryptor::with_compressor`] that reports the refused combination: a custom compressor with
    /// `compress` off is `Errors::Configuration` ("compressor: can't be used with compress: false",
    /// Rails `encryption/scheme.rb`).
    pub fn try_with_compressor<C: crate::crypto::Compressor + Send + Sync + 'static>(
        mut self,
        compress: bool,
    ) -> Res<Self> {
        if !compress && std::any::TypeId::of::<C>() != std::any::TypeId::of::<crate::crypto::Zlib>()
        {
            return Err(EncryptionError::of(
                ErrorKind::Configuration,
                "compressor: can't be used with compress: false",
            ));
        }
        self.custom = Some(Arc::new(ContentEncryptor::<C>::new(compress)));
        Ok(self)
    }

    fn codec(&self) -> &dyn ContentCodec {
        match &self.custom {
            Some(c) => c.as_ref(),
            None => &self.content,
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
        ctx.provider()
            .map_or_else(|| self.primary.as_ref(), |p| p.as_ref())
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
        key_provider::encrypt_with(self.codec(), provider, plaintext.as_bytes(), deterministic)
    }

    /// The content encryptor the scheme encrypts the payload with.
    #[must_use]
    pub const fn content(&self) -> &ContentEncryptor<Zlib> {
        &self.content
    }

    /// The compressor of this key set (Rails `encryptor.compressor`), as its type: [`crate::crypto::Zlib`]
    /// unless [`Encryptor::with_compressor`] set another.
    #[must_use]
    #[doc(hidden)]
    pub fn compressor_id(&self) -> std::any::TypeId {
        self.codec().compressor_id()
    }

    /// Whether payloads over the threshold are compressed (Rails `encryptor.compress?`).
    #[must_use]
    pub fn compress(&self) -> bool {
        self.codec().compress()
    }

    /// Whether plain text in the column is read as is (`support_unencrypted_data`).
    #[must_use]
    pub const fn supports_unencrypted(&self) -> bool {
        self.support_unencrypted
    }

    /// Whether `stored` is an encrypted message (Rails `encrypted?`).
    #[must_use]
    pub fn encrypted(&self, stored: &str) -> bool {
        self.codec().is_message(stored)
    }

    /// Decrypt a stored message, trying each key in the order listed. With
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

    #[doc(hidden)]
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
        let Ok(message) = JsonSerializer::load(stored) else {
            return if plain_ok {
                Ok(stored.to_owned())
            } else {
                Err(EncryptionError::of(
                    ErrorKind::Decryption,
                    "value is not an encrypted message",
                ))
            };
        };
        let provider = self.provider(deterministic, own, &ctx);
        let clear = key_provider::open_with(self.codec(), provider, &message)?;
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

impl Previous {
    /// What this scheme encrypts for `plaintext`.
    fn clear<'a>(&self, plaintext: &'a str) -> Cow<'a, str> {
        if self.downcase {
            Cow::Owned(plaintext.to_lowercase())
        } else {
            Cow::Borrowed(plaintext)
        }
    }
}

/// A custom text transform in place of the key-based cipher (Rails `encrypts :x, encryptor: ..`),
/// also usable as a previous scheme (`previous: { encryptor: .. }`).
pub trait TextCodec: Send + Sync {
    /// The stored text for `clear`.
    fn encrypt(&self, clear: &str) -> Res<String>;
    /// The clear text of `stored`; an error when `stored` is not this codec's output.
    fn decrypt(&self, stored: &str) -> Res<String>;
    /// Whether `stored` is this codec's output (Rails `encrypted?`).
    fn encrypted(&self, stored: &str) -> bool {
        self.decrypt(stored).is_ok()
    }
}

/// Which keys an attribute uses and whether it is queryable by equality.
pub trait Scheme: Send + Sync + 'static {
    /// `encrypts :email, deterministic: true`.
    const DETERMINISTIC: bool = false;
    /// `encrypts :email, downcase: true`: the value is lowercased before it is encrypted.
    const DOWNCASE: bool = false;
    /// `encrypts :email, previous: [..]`.
    #[must_use]
    fn previous() -> &'static [Previous] {
        &[]
    }
    /// `encrypts :x, deterministic: { fixed: .. }`: a deterministic attribute with a deterministic
    /// previous scheme writes through the oldest one, so equal values keep one ciphertext while
    /// the scheme list grows. Rails defaults to `true`; here it is opt-in.
    const FIXED: bool = false;
    /// Custom encryptors tried after the previous schemes (global `previous` entries that carry an
    /// `encryptor:`).
    #[must_use]
    fn previous_codecs() -> &'static [&'static dyn TextCodec] {
        &[]
    }
    /// `encrypts :x, encryptor: ..`: a custom transform replaces the key-based cipher.
    #[must_use]
    fn codec() -> Option<&'static dyn TextCodec> {
        None
    }
    /// The key set, built once at boot from the app's config.
    fn encryptor() -> &'static Encryptor;
    /// This attribute's own key provider (`encrypts :x, key_provider: ..` or `key: ..`); it wins
    /// over the context's and the configured ones.
    #[must_use]
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        None
    }
    /// `encrypts :name, support_unencrypted_data: true | false`: overrides the configured value
    /// for this attribute (`None` follows the configuration).
    const SUPPORT_UNENCRYPTED: Option<bool> = None;
    /// The default the database gives the text column, in clear text (`default: "<untitled>"` of the
    /// migration): a stored value equal to it is read as it is, not decrypted. Rails takes it from
    /// the schema; a scheme has to name it. `None`: such a row does not decrypt.
    const COLUMN_DEFAULT: Option<&'static str> = None;
}

static APP: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();
static MISSING: std::sync::OnceLock<Encryptor> = std::sync::OnceLock::new();

/// What a value of an encrypted column is refused with before keys are set.
pub(crate) const NO_KEYS: &str = "no encryption keys are set for `#[encrypts]` columns";

/// The key provider of an application that set no keys: every use is a configuration error.
struct NoKeys;

impl NoKeys {
    fn error() -> EncryptionError {
        EncryptionError::of(ErrorKind::Configuration, NO_KEYS)
    }
}

impl KeyProvider for NoKeys {
    fn encryption_key(&self) -> Res<crate::crypto::Key> {
        Err(Self::error())
    }
    fn decryption_keys(&self, _message: &crate::crypto::Message) -> Res<Vec<crate::crypto::Key>> {
        Err(Self::error())
    }
}

impl Encryptor {
    /// Make these the application's keys, the ones `#[encrypts]` columns use (Rails
    /// `config.active_record.encryption`). They are set once per process: `false` when keys were
    /// already set, and those stay.
    pub fn install(self) -> bool {
        APP.set(self).is_ok()
    }

    /// The application's keys ([`install`](Self::install)); `None` when none are set.
    #[must_use]
    pub fn installed() -> Option<&'static Self> {
        APP.get()
    }
}

/// The scheme of a `#[encrypts]` column: the application's keys ([`Encryptor::install`]).
/// `DETERMINISTIC` and `DOWNCASE` are the options of the attribute.
pub struct Configured<const DETERMINISTIC: bool = false, const DOWNCASE: bool = false>;

impl<const DETERMINISTIC: bool, const DOWNCASE: bool> Scheme
    for Configured<DETERMINISTIC, DOWNCASE>
{
    const DETERMINISTIC: bool = DETERMINISTIC;
    const DOWNCASE: bool = DOWNCASE;
    fn encryptor() -> &'static Encryptor {
        APP.get().unwrap_or_else(|| {
            MISSING.get_or_init(|| Encryptor::with_providers(NoKeys, NoKeys, false, true))
        })
    }
}

impl<S: Scheme> From<&str> for Encrypted<S> {
    fn from(plaintext: &str) -> Self {
        Self::new(plaintext)
    }
}

impl<S: Scheme> From<String> for Encrypted<S> {
    fn from(plaintext: String) -> Self {
        Self::new(plaintext)
    }
}

/// An encrypted attribute reads as its text.
impl<S: Scheme> std::ops::Deref for Encrypted<S> {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

/// A `text` column holding an encrypted string. The model field is `Option<Encrypted<S>>`; the
/// plaintext is `.0`.
pub struct Encrypted<S: Scheme>(
    pub String,
    PhantomData<S>,
    Option<String>,
    /// The text of the column it was read from. A write never takes it: `.0` may have changed since.
    Option<Box<str>>,
);

impl<S: Scheme> Encrypted<S> {
    /// Wrap plaintext for a write or an equality filter.
    pub fn new(plaintext: impl Into<String>) -> Self {
        Self(plaintext.into(), PhantomData, None, None)
    }

    /// The value a column holding `stored` reads as.
    fn read_from(stored: &str) -> Res<Self> {
        let mut value = Self::new(Self::decrypt_text(stored)?);
        value.3 = Some(stored.into());
        Ok(value)
    }

    /// The ciphertext this value was read from, while the value is still the one in it.
    fn persisted(&self) -> Option<&str> {
        let stored = self.3.as_deref().filter(|text| Self::encrypted(text))?;
        let unchanged = Self::decrypt_text(stored).is_ok_and(|clear| clear == self.0);
        unchanged.then_some(stored)
    }

    /// Whether this value was read from a column that holds it in clear text (with unencrypted data supported).
    pub(crate) fn read_in_clear(&self) -> bool {
        self.3.as_deref().is_some_and(|text| !Self::encrypted(text)) && Self::plain_supported()
    }

    /// Whether this scheme reads clear text.
    pub(crate) fn reads_clear_text() -> bool {
        Self::plain_supported()
    }

    /// Plaintext from bytes that may not be UTF-8: invalid sequences become `U+FFFD`, the Rust
    /// form of Rails' `forced_encoding_for_deterministic_encryption` (`value.encode(UTF_8,
    /// invalid: :replace, undef: :replace)`, `encryption/encryptor.rb:179-180`). Rust strings
    /// carry no encoding tag, so the other half of that option (keeping or forcing a tag) has no
    /// counterpart.
    #[must_use]
    pub fn from_utf8_lossy(bytes: &[u8]) -> Self {
        Self::new(String::from_utf8_lossy(bytes).into_owned())
    }

    fn lowered(plaintext: &str) -> Cow<'_, str> {
        // Without encryption the value is stored as given (Rails: the `Null` encryptor skips
        // the downcase along with the cipher).
        if S::DOWNCASE && encryption_context::mode() != encryption_context::Mode::Null {
            Cow::Owned(plaintext.to_lowercase())
        } else {
            Cow::Borrowed(plaintext)
        }
    }

    fn plain_supported() -> bool {
        S::SUPPORT_UNENCRYPTED.unwrap_or_else(|| S::encryptor().supports_unencrypted())
    }

    /// The current scheme's ciphertext of `plaintext`, ignoring `FIXED`.
    fn current_ciphertext(plaintext: &str) -> Res<String> {
        let clear = Self::lowered(plaintext);
        match S::codec() {
            Some(c) => {
                if encryption_context::mode() == encryption_context::Mode::Null {
                    Ok(clear.into_owned())
                } else {
                    c.encrypt(&clear)
                }
            }
            None => S::encryptor().encrypt_via(&clear, S::DETERMINISTIC, S::key_provider()),
        }
    }

    /// The text stored for `plaintext` (Rails `ciphertext_for`): the current scheme, or with
    /// `FIXED` the oldest deterministic previous one.
    pub fn ciphertext_for(plaintext: &str) -> Res<String> {
        if S::FIXED
            && S::DETERMINISTIC
            && let Some(prev) = S::previous().iter().find(|p| p.deterministic)
        {
            let clear = prev.clear(plaintext);
            return (prev.encryptor)().encrypt(&clear, true);
        }
        Self::current_ciphertext(plaintext)
    }

    /// Whether `stored` is an encrypted message (Rails `encrypted_attribute?` on the raw value).
    #[must_use]
    pub fn encrypted(stored: &str) -> bool {
        match S::codec() {
            Some(c) => c.encrypted(stored),
            None => S::encryptor().encrypted(stored),
        }
    }

    /// How many previous schemes a read tries (Rails `previous_types.count`): the declared ones,
    /// plus clear text when unencrypted data is supported.
    #[must_use]
    pub fn previous_scheme_count() -> usize {
        S::previous().len() + S::previous_codecs().len() + usize::from(Self::plain_supported())
    }

    /// The plaintext of `stored`: `stored` itself when it is the scheme's
    /// [`COLUMN_DEFAULT`](Scheme::COLUMN_DEFAULT), else the current scheme first, then each previous one, then (with
    /// unencrypted data supported) `stored` itself.
    pub fn decrypt_text(stored: &str) -> Res<String> {
        if S::COLUMN_DEFAULT == Some(stored) {
            return Ok(stored.to_owned());
        }
        let current = match S::codec() {
            Some(c) => {
                if encryption_context::mode() == encryption_context::Mode::Normal {
                    c.decrypt(stored)
                } else {
                    Ok(stored.to_owned())
                }
            }
            None => S::encryptor().decrypt_scheme(
                stored,
                S::DETERMINISTIC,
                S::key_provider(),
                Some(false),
            ),
        };
        if current.is_ok() {
            return current;
        }
        for prev in S::previous() {
            if let Ok(clear) =
                (prev.encryptor)().decrypt_scheme(stored, prev.deterministic, None, Some(false))
            {
                return Ok(clear);
            }
        }
        for c in S::previous_codecs() {
            if let Ok(clear) = c.decrypt(stored) {
                return Ok(clear);
            }
        }
        // Clear text is what is not a message: one that no key opens stays an error.
        let clear_text = S::codec().is_some() || JsonSerializer::load(stored).is_err();
        if clear_text && Self::plain_supported() {
            Ok(stored.to_owned())
        } else {
            current
        }
    }

    /// Every value `plaintext` may be stored as: under the current scheme and each previous
    /// deterministic one, plus the plain text when unencrypted data is supported. Use with
    /// `in_list` (Rails `ExtendedDeterministicQueries`).
    #[must_use]
    pub fn stored_forms(plaintext: &str) -> Vec<String> {
        Self::candidates(plaintext)
            .into_iter()
            .filter_map(|c| c.2)
            .collect()
    }

    /// The forms of `plaintext` one per key, the order Rails' uniqueness validator queries them in: the
    /// current ciphertext, each previous deterministic scheme's, then the clear text when supported. Equal
    /// forms are kept (see `EncryptedColumn::unique_forms`).
    #[must_use]
    pub fn unique_forms(plaintext: &str) -> Vec<String> {
        let mut out = Vec::new();
        // The first query serializes as a write does: with `FIXED` (a deterministic attribute with a
        // deterministic previous scheme) that is the oldest scheme (`serialize_with_oldest`,
        // encrypted_attribute_type.rb:126), so it and the oldest previous scheme's query are one form
        // twice, and a duplicate is reported once per query.
        if let Ok(t) = Self::ciphertext_for(plaintext) {
            out.push(t);
        }
        for prev in S::previous().iter().filter(|p| p.deterministic) {
            let clear = prev.clear(plaintext);
            if let Ok(t) = (prev.encryptor)().encrypt(&clear, true) {
                // Rails runs a previous type's query under `without_encryption`, where the attribute's own
                // `downcase` is applied to the ciphertext TEXT: on a DOWNCASE scheme it can no longer match.
                out.push(if S::DOWNCASE { t.to_lowercase() } else { t });
            }
        }
        for c in S::previous_codecs() {
            if let Ok(t) = c.encrypt(plaintext) {
                out.push(if S::DOWNCASE { t.to_lowercase() } else { t });
            }
        }
        if Self::plain_supported() {
            out.push(Self::lowered(plaintext).into_owned());
        }
        out
    }

    /// Every value `plaintext` may be stored as: see [`Encrypted::stored_forms`], wrapped for a
    /// filter.
    #[must_use]
    pub fn candidates(plaintext: &str) -> Vec<Self> {
        let mut out = Vec::new();
        let mut push = |text: String| {
            if !out.iter().any(|e: &Self| e.2.as_deref() == Some(&text)) {
                let mut e = Self::new(plaintext);
                e.2 = Some(text);
                out.push(e);
            }
        };
        if let Ok(t) = Self::current_ciphertext(plaintext) {
            push(t);
        }
        for prev in S::previous().iter().filter(|p| p.deterministic) {
            let clear = prev.clear(plaintext);
            if let Ok(t) = (prev.encryptor)().encrypt(&clear, true) {
                push(t);
            }
        }
        for c in S::previous_codecs() {
            if let Ok(t) = c.encrypt(plaintext) {
                push(t);
            }
        }
        if Self::plain_supported() {
            // Rails' clean-text type downcases like the scheme does.
            push(Self::lowered(plaintext).into_owned());
        }
        out
    }
}

/// `Debug` (the plaintext is not printed: Rails' `filter_attributes` for encrypted columns) and
/// `PartialEq` (by plaintext) of an encrypted column type over the scheme trait `$scheme`.
macro_rules! filtered_impls {
    ($name:ident, $scheme:ident) => {
        impl<S: $scheme> std::fmt::Debug for $name<S> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($name), "([FILTERED])"))
            }
        }

        impl<S: $scheme> PartialEq for $name<S> {
            fn eq(&self, other: &Self) -> bool {
                self.0 == other.0
            }
        }
    };
}
#[cfg(feature = "msgpack")]
pub(crate) use filtered_impls;

impl<S: Scheme> Clone for Encrypted<S> {
    fn clone(&self) -> Self {
        let mut c = Self::new(self.0.clone());
        c.2.clone_from(&self.2);
        c.3.clone_from(&self.3);
        c
    }
}

filtered_impls!(Encrypted, Scheme);

/// A dumped record carries the ciphertext, never the plaintext (Rails `Marshal.dump` of a record
/// keeps the encrypted attribute encrypted).
impl<S: Scheme> serde::Serialize for Encrypted<S> {
    fn serialize<Z: serde::Serializer>(
        &self,
        serializer: Z,
    ) -> std::result::Result<Z::Ok, Z::Error> {
        match self.to_bind() {
            Bind::Text(text) => serializer.serialize_str(&text),
            _ => Err(serde::ser::Error::custom("value cannot be encrypted")),
        }
    }
}

/// Loading a dumped record decrypts the ciphertext again.
impl<'de, S: Scheme> serde::Deserialize<'de> for Encrypted<S> {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::decrypt_text(&text)
            .map(Self::new)
            .map_err(serde::de::Error::custom)
    }
}

type DeclaredListener = fn(&'static str, &'static str);

static LISTENERS: std::sync::Mutex<Vec<DeclaredListener>> = std::sync::Mutex::new(Vec::new());
static LISTENING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Rails `ActiveRecord::Encryption.on_encrypted_attribute_declared`: `listener(table, attribute)`
/// runs once for each encrypted column of a model, the first time that model is registered
/// ([`declare_encrypted_attributes`], also called by every query on it). Encrypted columns are
/// declared by type here, so registration is the closest run-time event to Rails' `encrypts`.
pub fn on_encrypted_attribute_declared(listener: fn(&'static str, &'static str)) {
    if let Ok(mut list) = LISTENERS.lock() {
        list.push(listener);
        LISTENING.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// Register `M`'s encrypted columns: each one not seen before is announced to the listeners.
#[inline(always)]
pub fn declare_encrypted_attributes<M: crate::model::Model>() {
    declare_columns(M::TABLE, M::COLUMNS);
}

pub(crate) fn declare_columns(table: &'static str, columns: &'static [crate::model::ColumnInfo]) {
    // Every query of the model comes here, so what was announced is looked up without a lock.
    static MODELS: OnceMap<(&str, usize), ()> = OnceMap::new();
    static COLUMNS: OnceMap<(&str, &str), ()> = OnceMap::new();
    if columns.iter().all(|c| c.encryption.is_none()) {
        return;
    }
    if !LISTENING.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let model = (table, columns.as_ptr() as usize);
    if MODELS.get(&model).is_some() {
        return;
    }
    // A copy, so that a listener may query the model or add a listener.
    let Ok(listeners) = LISTENERS.lock().map(|list| list.clone()) else {
        return;
    };
    for column in columns.iter().filter(|c| c.encryption.is_some()) {
        let mut new = false;
        COLUMNS.get_or_insert_with((table, column.name), || new = true);
        if new {
            for listener in &listeners {
                listener(table, column.name);
            }
        }
    }
    MODELS.key(model);
}

/// How many of the oldest and of the newest rows [`undecryptable_columns`] reads.
const SAMPLE: usize = 20;

/// The encrypted text columns of `M` that hold a value the configured keys do not decrypt. A
/// lookup by such a column finds nothing and reports nothing, so a wrong key is looked for in
/// the stored values: those of the first and the last rows by primary key, at most two
/// statements on an index.
#[doc(hidden)]
pub async fn undecryptable_columns<M: crate::model::Model, E: crate::exec::Executor>(
    db: &E,
) -> Result<Vec<&'static str>> {
    undecryptable_columns_of(M::TABLE, M::COLUMNS, &crate::exec::Erased::new(db)).await
}

/// [`undecryptable_columns`] of one table: a single copy serves every model.
#[doc(hidden)]
pub async fn undecryptable_columns_of<E: crate::exec::Executor>(
    table: &'static str,
    all: &'static [crate::model::ColumnInfo],
    db: &E,
) -> Result<Vec<&'static str>> {
    let columns: Vec<_> = all
        .iter()
        .filter(|c| c.logical == LogicalType::Text)
        .filter_map(|c| c.encryption.as_ref().map(|e| (c.name, e.open)))
        .collect();
    let keys: Vec<_> = all.iter().filter(|c| c.primary_key).collect();
    if columns.is_empty() || keys.is_empty() {
        return Ok(Vec::new());
    }
    let list = |names: Vec<&str>, end: &str| {
        names
            .iter()
            .map(|name| format!("{}{end}", crate::raw::quoting::quote_column_name(name)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let selected = list(columns.iter().map(|(name, _)| *name).collect(), "");
    let mut found = Vec::new();
    for direction in [" ASC", " DESC"] {
        let sql = format!(
            "SELECT {selected} FROM {} ORDER BY {} LIMIT {SAMPLE}",
            crate::raw::quoting::quote_table_name(table),
            list(keys.iter().map(|c| c.name).collect(), direction),
        );
        let rows = crate::raw::select_all(&sql).run().on(db).await?;
        for (index, (name, open)) in columns.iter().enumerate() {
            let unreadable = rows
                .rows()
                .iter()
                .any(|row| matches!(row.get(index), Some(crate::raw::Cast::Text(stored)) if open(stored).is_none()));
            if unreadable && !found.contains(name) {
                found.push(*name);
            }
        }
        // Every row was in the first statement.
        if rows.len() < SAMPLE {
            break;
        }
    }
    Ok(found)
}

impl<S: Scheme> SqlType for Encrypted<S> {
    const LOGICAL: LogicalType = LogicalType::Text;
    const ENCRYPTION: Option<crate::types::EncryptedColumn> = Some(crate::types::EncryptedColumn {
        deterministic: S::DETERMINISTIC,
        downcase: S::DOWNCASE,
        open: |stored| Self::decrypt_text(stored).ok(),
        stored_forms: |plain| Self::stored_forms(plain),
        unique_forms: |plain| Self::unique_forms(plain),
        extends_queries: || S::encryptor().extend_queries,
        sealed: |stored| Encrypted::<S>::encrypted(stored),
    });
    fn to_bind(&self) -> Bind {
        if let Some(text) = &self.2 {
            return Bind::Text(text.clone());
        }
        match READING.get() {
            Reading::Persisted => {
                if let Some(text) = self.persisted() {
                    return Bind::Text(text.to_owned());
                }
            }
            Reading::Raw => return Bind::Text(self.3.as_deref().unwrap_or(&self.0).to_owned()),
            Reading::ForWrite => {}
        }
        match Self::ciphertext_for(&self.0) {
            Ok(text) => Bind::Text(text),
            // A key provider that cannot hand out a key (Rails: `Errors::Encryption` on save) fails
            // the write; binding NULL or an empty message would silently lose the value.
            Err(e) => Bind::Unencodable(format!("value cannot be encrypted: {e}")),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_string(index)? {
            None => Ok(None),
            Some(text) => Self::read_from(&text)
                .map(Some)
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Text(text) => Self::read_from(text).ok(),
            _ => None,
        }
    }
}

bind_operand!([S: Scheme] Encrypted<S>);

impl<X, T, S: Scheme> Present<X, T> for Encrypted<S> {}

/// Clear text is a value for an encrypted column: `.set(User::ssn, "..")`,
/// `.filter(User::email.eq("a@b.c"))`.
macro_rules! text_operand {
    ($($ty:ty),*) => {$(
        #[diagnostic::do_not_recommend]
        impl<X, S: Scheme> Operand<X, Encrypted<S>> for $ty
        where
            X: IntoExpr<Type = Encrypted<S>>,
        {
            type Out = X::Scope;
            type Null = NotNull;
            fn operand_node(self) -> Fragment {
                Fragment(crate::ast::Node::Bind(Encrypted::<S>::new(self).to_bind()))
            }
        }
        #[diagnostic::do_not_recommend]
        impl<X, S: Scheme> Value<X, Encrypted<S>> for $ty {
            fn into_bind(self) -> Bind {
                Encrypted::<S>::new(self).to_bind()
            }
        }
    )*};
}
text_operand!(&str, String, &String);

/// `Some(clear text)` for a nullable `#[encrypts]` column.
impl<S: Scheme> crate::expr::Given<Encrypted<S>> for String {
    fn given_bind(self) -> Bind {
        Encrypted::<S>::new(self).to_bind()
    }
}

/// What an [`Encrypted`] value answers as its bind.
#[derive(Clone, Copy)]
enum Reading {
    /// The text a write stores.
    ForWrite,
    /// [`EncryptedRecord::ciphertext_for`]: an unchanged value answers the ciphertext it was read from.
    Persisted,
    /// [`EncryptedRecord::encrypted_attribute`]: the text the value was read from, clear or not; its own when it was assigned.
    Raw,
}

thread_local! {
    static READING: std::cell::Cell<Reading> = const { std::cell::Cell::new(Reading::ForWrite) };
}

/// The text of the encrypted column `name` of `record`, read as `reading` says.
fn text_of_column<M: crate::model::Keyed>(
    record: &M,
    name: &str,
    reading: Reading,
) -> Option<String> {
    struct Reset(Reading);
    impl Drop for Reset {
        fn drop(&mut self) {
            READING.set(self.0);
        }
    }
    let encrypted = |c: &&crate::model::ColumnInfo| c.name == name && c.encryption.is_some();
    let column = M::COLUMNS.iter().find(encrypted)?;
    let _reset = Reset(READING.replace(reading));
    match crate::model::bind_of(record, column.name)? {
        Bind::Text(text) => Some(text),
        _ => None,
    }
}

// ---- record-level API (Rails `encrypt` / `decrypt` / `ciphertext_for` on a record) --------------

/// What a record does with its encrypted columns beyond reading and writing them.
#[loco_orm_macros::terminals]
pub trait EncryptedRecord: crate::model::Keyed + crate::model::Writable {
    /// The ciphertext of `attribute` (Rails `ciphertext_for`): the one the row holds while the value is as it was read,
    /// else that of the value now. `None` when the column is not encrypted or holds NULL.
    #[must_use]
    fn ciphertext_for(&self, attribute: &str) -> Option<String> {
        text_of_column(self, attribute, Reading::Persisted)
    }

    /// Whether `attribute`, a column or an alias, is encrypted and the row holds it as ciphertext (Rails
    /// `encrypted_attribute?`): `false` for clear text read under `support_unencrypted_data` and for a value
    /// assigned since. An `EncryptedSerialized` value does not keep the text it was read from and answers `true`.
    #[must_use]
    fn encrypted_attribute(&self, attribute: &str) -> bool {
        let alias = Self::ALIASES.iter().find(|(alias, _)| *alias == attribute);
        let name = alias.map_or(attribute, |(_, name)| *name);
        let column = Self::COLUMNS.iter().find(|c| c.name == name);
        column.and_then(|c| c.encryption).is_some_and(|encryption| {
            let stored = text_of_column(self, name, Reading::Raw);
            stored.is_some_and(|text| (encryption.sealed)(&text))
        })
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

// ---- binary columns (Rails `encrypts :logo` on a `binary` column) --------------------------------

impl Encryptor {
    /// Encrypt raw bytes; the stored value is the message text as bytes (a `bytea`/`blob` column
    /// holds Rails' JSON message, not the ciphertext alone).
    pub fn encrypt_json_bytes(
        &self,
        clear: &[u8],
        deterministic: bool,
        own: Option<&dyn KeyProvider>,
    ) -> Res<Vec<u8>> {
        let ctx = encryption_context::current();
        if ctx.current_mode() == encryption_context::Mode::Null {
            return Ok(clear.to_vec());
        }
        let provider = self.provider(deterministic, own, &ctx);
        key_provider::encrypt_with(self.codec(), provider, clear, deterministic)
            .map(String::into_bytes)
    }

    /// The bytes a stored message holds. With `support_unencrypted_data`, a value that is not a
    /// message is returned as is.
    pub fn decrypt_json_bytes(
        &self,
        stored: &[u8],
        deterministic: bool,
        own: Option<&dyn KeyProvider>,
        support_unencrypted: Option<bool>,
    ) -> Res<Vec<u8>> {
        let ctx = encryption_context::current();
        if ctx.current_mode() != encryption_context::Mode::Normal {
            return Ok(stored.to_vec());
        }
        let message = std::str::from_utf8(stored)
            .ok()
            .and_then(|text| JsonSerializer::load(text).ok());
        match message {
            Some(message) => {
                let provider = self.provider(deterministic, own, &ctx);
                key_provider::open_with(self.codec(), provider, &message)
            }
            None if support_unencrypted.unwrap_or(self.support_unencrypted) => Ok(stored.to_vec()),
            None => Err(EncryptionError::of(
                ErrorKind::Decryption,
                "value is not an encrypted message",
            )),
        }
    }
}

fn open_bytes<S: Scheme>(stored: &[u8]) -> Res<Vec<u8>> {
    let current = S::encryptor().decrypt_json_bytes(
        stored,
        S::DETERMINISTIC,
        S::key_provider(),
        S::SUPPORT_UNENCRYPTED,
    );
    if current.is_ok() {
        return current;
    }
    for prev in S::previous() {
        if let Ok(clear) =
            (prev.encryptor)().decrypt_json_bytes(stored, prev.deterministic, None, None)
        {
            return Ok(clear);
        }
    }
    current
}

fn seal_bytes<S: Scheme>(clear: &[u8]) -> Bind {
    match S::encryptor().encrypt_json_bytes(clear, S::DETERMINISTIC, S::key_provider()) {
        Ok(stored) => Bind::Bytes(stored),
        // As for text: an unencryptable value fails the write, it is never stored as NULL.
        Err(e) => Bind::Unencodable(format!("value cannot be encrypted: {e}")),
    }
}

/// A `bytea`/`blob` column holding encrypted bytes (Rails `encrypts :logo` on a binary column).
/// The model field is `Option<EncryptedBytes<S>>`; the plaintext is `.0`.
pub struct EncryptedBytes<S: Scheme>(pub Vec<u8>, PhantomData<S>);

impl<S: Scheme> EncryptedBytes<S> {
    /// Wrap plaintext for a write.
    pub fn new(plaintext: impl Into<Vec<u8>>) -> Self {
        Self(plaintext.into(), PhantomData)
    }

    /// The bytes stored for `plaintext` (Rails `ciphertext_for`).
    pub fn ciphertext_for(plaintext: &[u8]) -> Res<Vec<u8>> {
        S::encryptor().encrypt_json_bytes(plaintext, S::DETERMINISTIC, S::key_provider())
    }
}

impl<S: Scheme> Clone for EncryptedBytes<S> {
    fn clone(&self) -> Self {
        Self::new(self.0.clone())
    }
}

filtered_impls!(EncryptedBytes, Scheme);

impl<S: Scheme> SqlType for EncryptedBytes<S> {
    const LOGICAL: LogicalType = LogicalType::Bytes;
    fn to_bind(&self) -> Bind {
        seal_bytes::<S>(&self.0)
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_bytes(index)? {
            None => Ok(None),
            Some(stored) => open_bytes::<S>(&stored)
                .map(|p| Some(Self::new(p)))
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Bytes(stored) => open_bytes::<S>(stored).ok().map(Self::new),
            _ => None,
        }
    }
}

bind_operand!([S: Scheme] EncryptedBytes<S>);

impl<X, T, S: Scheme> Present<X, T> for EncryptedBytes<S> {}

/// `new`, `Clone`, `Debug` (filtered) and `PartialEq` of a `(T, PhantomData<S>)` wrapper.
macro_rules! wrapper_impls {
    ($name:ident) => {
        impl<T, S: Scheme> $name<T, S> {
            /// Wrap a value for a write.
            pub const fn new(value: T) -> Self {
                Self(value, PhantomData)
            }
        }

        impl<T: Clone, S: Scheme> Clone for $name<T, S> {
            fn clone(&self) -> Self {
                Self::new(self.0.clone())
            }
        }

        impl<T, S: Scheme> std::fmt::Debug for $name<T, S> {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($name), "([FILTERED])"))
            }
        }

        impl<T: PartialEq, S: Scheme> PartialEq for $name<T, S> {
            fn eq(&self, other: &Self) -> bool {
                self.0 == other.0
            }
        }
    };
}

/// A `bytea`/`blob` column holding an encrypted, serialized value (Rails
/// `serialize :logo, coder: JSON` with `encrypts :logo` on a binary column): `T` is written as
/// JSON, and the JSON is encrypted.
pub struct EncryptedJson<T, S: Scheme>(pub T, PhantomData<S>);

wrapper_impls!(EncryptedJson);

impl<T, S: Scheme> SqlType for EncryptedJson<T, S>
where
    T: serde::Serialize + serde::de::DeserializeOwned + Clone + Send + Sync + 'static,
{
    const LOGICAL: LogicalType = LogicalType::Bytes;
    fn to_bind(&self) -> Bind {
        match crate::json_document::text_of(&self.0) {
            Ok(json) => seal_bytes::<S>(json.as_bytes()),
            Err(message) => Bind::Unencodable(message),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_bytes(index)? {
            None => Ok(None),
            Some(stored) => open_bytes::<S>(&stored)
                .map_err(|e| e.to_string())
                .and_then(|json| serde_json::from_slice(&json).map_err(|e| e.to_string()))
                .map(|v| Some(Self::new(v)))
                .map_err(|e| Error::decode(index, e)),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Bytes(stored) => {
                let json = open_bytes::<S>(stored).ok()?;
                serde_json::from_slice(&json).ok().map(Self::new)
            }
            _ => None,
        }
    }
}

// ---- json columns (Rails `encrypts :metadata` on a `json` column) ------------------------

/// A `json` column holding an encrypted document (Rails `encrypts :metadata` on a json column): `T`
/// is written as JSON, the JSON text is encrypted, and the encrypted message (itself a JSON
/// object) is stored as the column's value, so PostgreSQL accepts it for a `json` column where
/// [`Encrypted`] (a text bind) would be refused.
pub struct EncryptedDocument<T, S: Scheme>(pub T, PhantomData<S>);

wrapper_impls!(EncryptedDocument);

impl<T, S: Scheme> SqlType for EncryptedDocument<T, S>
where
    T: serde::Serialize + serde::de::DeserializeOwned + Clone + Send + Sync + 'static,
{
    const LOGICAL: LogicalType = LogicalType::Json;
    fn to_bind(&self) -> Bind {
        let text = match crate::json_document::text_of(&self.0) {
            Ok(text) => text,
            Err(message) => return Bind::Unencodable(message),
        };
        match Encrypted::<S>::ciphertext_for(&text) {
            Ok(sealed) => match serde_json::from_str(&sealed) {
                Ok(value) => Bind::Json(value),
                Err(e) => Bind::Unencodable(format!("the encrypted message is not JSON: {e}")),
            },
            Err(e) => Bind::Unencodable(format!("value cannot be encrypted: {e}")),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_json(index)? {
            None => Ok(None),
            Some(stored) => Encrypted::<S>::decrypt_text(&stored.to_string())
                .map_err(|e| e.to_string())
                .and_then(|json| serde_json::from_str(&json).map_err(|e| e.to_string()))
                .map(|v| Some(Self::new(v)))
                .map_err(|e| Error::decode(index, e)),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Json(stored) => {
                let json = Encrypted::<S>::decrypt_text(&stored.to_string()).ok()?;
                serde_json::from_str(&json).ok().map(Self::new)
            }
            _ => None,
        }
    }
}

// ---- serialized text columns (Rails `serialize :state, type: Array` with `encrypts :state`) ------

/// A `text` column holding an encrypted, serialized value (Rails `serialize :state` with
/// `encrypts :state`): `T` is written as JSON, and the JSON is encrypted. The model field is
/// `Option<EncryptedSerialized<T, S>>`; the value is `.0`.
pub struct EncryptedSerialized<T, S: Scheme>(pub T, PhantomData<S>);

wrapper_impls!(EncryptedSerialized);

impl<T, S: Scheme> SqlType for EncryptedSerialized<T, S>
where
    T: serde::Serialize + serde::de::DeserializeOwned + Clone + Send + Sync + 'static,
{
    const LOGICAL: LogicalType = LogicalType::Text;
    const ENCRYPTION: Option<crate::types::EncryptedColumn> = Some(crate::types::EncryptedColumn {
        deterministic: S::DETERMINISTIC,
        downcase: false,
        open: |stored| Encrypted::<S>::decrypt_text(stored).ok(),
        stored_forms: |plain| Encrypted::<S>::stored_forms(plain),
        unique_forms: |plain| Encrypted::<S>::unique_forms(plain),
        extends_queries: || S::encryptor().extend_queries,
        sealed: |stored| Encrypted::<S>::encrypted(stored),
    });
    fn to_bind(&self) -> Bind {
        match crate::json_document::text_of(&self.0) {
            Ok(json) => {
                let mut value = Encrypted::<S>::new(json);
                if matches!(READING.get(), Reading::Raw) {
                    value.2 = Encrypted::<S>::ciphertext_for(&value.0).ok();
                }
                value.to_bind()
            }
            Err(message) => Bind::Unencodable(message),
        }
    }
    fn decode(row: &Row, index: usize) -> Result<Option<Self>> {
        match row.get_string(index)? {
            None => Ok(None),
            Some(text) => Encrypted::<S>::decrypt_text(&text)
                .map_err(|e| e.to_string())
                .and_then(|json| serde_json::from_str(&json).map_err(|e| e.to_string()))
                .map(|v| Some(Self::new(v)))
                .map_err(|e| Error::decode(index, e)),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Text(text) => {
                let json = Encrypted::<S>::decrypt_text(text).ok()?;
                serde_json::from_str(&json).ok().map(Self::new)
            }
            _ => None,
        }
    }
}

/// The parameter names an application should filter from its logs for the encrypted columns of `M` (Rails
/// `ActiveRecord::Encryption::AutoFilteredParameters`): `model.column` in the dot notation, the model's underscored
/// name. A column named in `excluded` (`excluded_from_filter_parameters`) is left out.
#[must_use]
pub fn auto_filtered_parameters<M: crate::model::Model>(excluded: &[&str]) -> Vec<String> {
    let mut model = String::new();
    for (at, c) in M::NAME.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if at > 0 {
                model.push('_');
            }
            model.push(c.to_ascii_lowercase());
        } else {
            model.push(c);
        }
    }
    M::COLUMNS
        .iter()
        .filter(|c| c.encryption.is_some() && !excluded.contains(&c.name))
        .map(|c| format!("{model}.{}", c.name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(primary: serde_json::Value) -> EncryptionConfig {
        serde_json::from_value(serde_json::json!({
            "primary_key": primary, "deterministic_key": "same", "key_derivation_salt": "salt"
        }))
        .unwrap()
    }

    #[test]
    fn the_last_primary_key_encrypts_and_every_one_decrypts() {
        let with = |keys| Encryptor::new(&config(keys)).unwrap();
        let old = with(serde_json::json!("old"));
        let both = with(serde_json::json!(["old", "new"]));
        let new = with(serde_json::json!("new"));
        let before = old.encrypt("text", false).unwrap();
        let after = both.encrypt("text", false).unwrap();
        assert_eq!(both.decrypt(&before, false).unwrap(), "text");
        assert_eq!(both.decrypt(&after, false).unwrap(), "text");
        assert_eq!(new.decrypt(&after, false).unwrap(), "text");
        assert!(old.decrypt(&after, false).is_err());
    }

    #[test]
    fn an_empty_key_list_is_an_error() {
        let error = Encryptor::new(&config(serde_json::json!([])))
            .err()
            .unwrap();
        assert!(error.to_string().contains("must not be empty"), "{error}");
    }
}
