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
//! Divergences from Rails: keys are derived with HKDF-SHA256 (Rails: PBKDF2-HMAC-SHA1), payloads
//! are not compressed, and the message serializer is JSON only.

use aes_gcm::aead::{AeadInPlace, KeyInit as AeadKeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use sha2::Sha256;
use std::marker::PhantomData;

use crate::ast::Node;
use crate::driver::Row;
use crate::error::{Error, Result};
use crate::expr::{Fragment, IntoExpr, Operand, Present, Value};
use crate::types::{Bind, LogicalType, NotNull, SqlType};

type HmacSha256 = Hmac<Sha256>;
type Res<T> = std::result::Result<T, EncryptionError>;

/// A key that cannot be used, or a value that cannot be encrypted or decrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptionError(String);

impl EncryptionError {
    fn new(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl std::fmt::Display for EncryptionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for EncryptionError {}

const IV_LEN: usize = 12;
const TAG_LEN: usize = 16;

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
}

/// A built key set: derives 256-bit keys, encrypts and decrypts messages.
pub struct Encryptor {
    primary: Vec<[u8; 32]>,
    deterministic: Vec<[u8; 32]>,
    support_unencrypted: bool,
}

fn derive(secret: &str, salt: &str) -> Res<[u8; 32]> {
    if secret.is_empty() {
        return Err(EncryptionError::new("encryption key must not be empty"));
    }
    let mut out = [0u8; 32];
    Hkdf::<Sha256>::new(Some(salt.as_bytes()), secret.as_bytes())
        .expand(b"loco-orm encryption", &mut out)
        .map_err(|_| EncryptionError::new("encryption key derivation failed"))?;
    Ok(out)
}

impl Encryptor {
    /// Derive the keys from the config. An empty key is an error.
    pub fn new(config: &EncryptionConfig) -> Res<Self> {
        let keys = |m: &OneOrMany| -> Res<Vec<[u8; 32]>> {
            m.list()
                .into_iter()
                .map(|k| derive(k, &config.key_derivation_salt))
                .collect()
        };
        Ok(Self {
            primary: keys(&config.primary_key)?,
            deterministic: keys(&config.deterministic_key)?,
            support_unencrypted: config.support_unencrypted_data,
        })
    }

    fn seal(key: &[u8; 32], iv: [u8; IV_LEN], plaintext: &str) -> Res<String> {
        let cipher =
            Aes256Gcm::new_from_slice(key).map_err(|_| EncryptionError::new("bad key length"))?;
        let mut buf = plaintext.as_bytes().to_vec();
        let tag = cipher
            .encrypt_in_place_detached(Nonce::from_slice(&iv), b"", &mut buf)
            .map_err(|_| EncryptionError::new("encryption failed"))?;
        let message = serde_json::json!({
            "p": B64.encode(&buf),
            "h": { "iv": B64.encode(iv), "at": B64.encode(tag) },
        });
        Ok(message.to_string())
    }

    /// Encrypt `plaintext`. A deterministic encryption of equal text is equal.
    pub fn encrypt(&self, plaintext: &str, deterministic: bool) -> Res<String> {
        if deterministic {
            let key = self.deterministic[0];
            let mut mac = <HmacSha256 as KeyInit>::new_from_slice(&key)
                .map_err(|_| EncryptionError::new("bad key length"))?;
            mac.update(plaintext.as_bytes());
            let digest = mac.finalize().into_bytes();
            let mut iv = [0u8; IV_LEN];
            iv.copy_from_slice(&digest[..IV_LEN]);
            Self::seal(&key, iv, plaintext)
        } else {
            let mut iv = [0u8; IV_LEN];
            iv.copy_from_slice(&uuid::Uuid::new_v4().as_bytes()[..IV_LEN]);
            Self::seal(&self.primary[0], iv, plaintext)
        }
    }

    /// Decrypt a stored message, trying the current key then the retired ones. With
    /// `support_unencrypted_data`, text that is not a message is returned as is.
    pub fn decrypt(&self, stored: &str, deterministic: bool) -> Res<String> {
        let Some((payload, iv, tag)) = parse(stored) else {
            return if self.support_unencrypted {
                Ok(stored.to_owned())
            } else {
                Err(EncryptionError::new("value is not an encrypted message"))
            };
        };
        let keys = if deterministic {
            &self.deterministic
        } else {
            &self.primary
        };
        for key in keys {
            let Ok(cipher) = Aes256Gcm::new_from_slice(key) else {
                continue;
            };
            let mut buf = payload.clone();
            if cipher
                .decrypt_in_place_detached(Nonce::from_slice(&iv), b"", &mut buf, (&tag).into())
                .is_ok()
            {
                return String::from_utf8(buf)
                    .map_err(|_| EncryptionError::new("decrypted value is not UTF-8"));
            }
        }
        Err(EncryptionError::new(
            "could not decrypt the value with any configured key",
        ))
    }
}

fn parse(stored: &str) -> Option<(Vec<u8>, [u8; IV_LEN], [u8; TAG_LEN])> {
    let v: serde_json::Value = serde_json::from_str(stored).ok()?;
    let payload = B64.decode(v.get("p")?.as_str()?).ok()?;
    let h = v.get("h")?;
    let iv: [u8; IV_LEN] = B64.decode(h.get("iv")?.as_str()?).ok()?.try_into().ok()?;
    let tag: [u8; TAG_LEN] = B64.decode(h.get("at")?.as_str()?).ok()?.try_into().ok()?;
    Some((payload, iv, tag))
}

/// Which keys an attribute uses and whether it is queryable by equality.
pub trait Scheme: Send + Sync + 'static {
    /// `encrypts :email, deterministic: true`.
    const DETERMINISTIC: bool = false;
    /// The key set, built once at boot from the app's config.
    fn encryptor() -> &'static Encryptor;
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
        match S::encryptor().encrypt(&self.0, S::DETERMINISTIC) {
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
                .decrypt(&text, S::DETERMINISTIC)
                .map(|p| Some(Self::new(p)))
                .map_err(|e| Error::decode(index, e.to_string())),
        }
    }
    fn from_bind(bind: &Bind) -> Option<Self> {
        match bind {
            Bind::Text(text) => S::encryptor()
                .decrypt(text, S::DETERMINISTIC)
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
