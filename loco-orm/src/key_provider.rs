//! Key providers (Rails `ActiveRecord::Encryption::{KeyProvider, DerivedSecretKeyProvider,
//! DeterministicKeyProvider, EnvelopeEncryptionKeyProvider}`).
//!
//! A provider answers two questions: *which key encrypts a new value* and *which keys may
//! decrypt this stored message*. [`Encryptor`](crate::Encryptor) asks it on every call, so a
//! provider can rotate keys, derive them from passwords, or hand out a fresh key per message
//! (envelope encryption). Rails' global `store_key_references` switch is a constructor argument
//! here, and the key derivation salt is passed in instead of read from global config.
//!
//! A [`Key`]'s id is Rails' `Key#id`, the first four hex digits of `SHA-1(secret)`; an id the
//! provider does not know yields no keys (so decryption fails with `Decryption`).

use sha2::Digest as _;

use crate::crypto::{
    Cipher, ContentCodec, EncryptionError, ErrorKind, Header, JsonSerializer, Key, KeyGenerator,
    Message, Res, ENCRYPTED_DATA_KEY, ENCRYPTED_DATA_KEY_ID,
};

/// The id of a key: a short fingerprint stored in the message when `store_key_references` is on
/// (Rails `Key#id`: the first four hex digits of the SHA-1 of the secret).
#[must_use]
pub fn key_id(key: &Key) -> String {
    let digest = sha1::Sha1::digest(&key.secret);
    format!("{:02x}{:02x}", digest[0], digest[1])
}

/// Where keys come from.
pub trait KeyProvider: Send + Sync {
    /// The key that encrypts the next value, with its public tags (the headers it adds).
    fn encryption_key(&self) -> Res<Key>;
    /// The keys that may decrypt `message`: all of them, or the one the message refers to.
    fn decryption_keys(&self, message: &Message) -> Res<Vec<Key>>;
}

/// A fixed list of keys: the last one encrypts, every one decrypts (Rails `KeyProvider.new`).
#[derive(Debug, Clone)]
pub struct StaticKeyProvider {
    keys: Vec<Key>,
    store_key_references: bool,
}

impl StaticKeyProvider {
    /// Keys in rotation order, oldest first.
    #[must_use]
    pub const fn new(keys: Vec<Key>) -> Self {
        Self {
            keys,
            store_key_references: false,
        }
    }

    /// Store the id of the encrypting key in each message, so decryption tries only that key.
    #[must_use]
    pub const fn store_key_references(mut self, on: bool) -> Self {
        self.store_key_references = on;
        self
    }
}

impl KeyProvider for StaticKeyProvider {
    fn encryption_key(&self) -> Res<Key> {
        let mut key = self
            .keys
            .last()
            .cloned()
            .ok_or_else(|| EncryptionError::new("no key configured"))?;
        if self.store_key_references {
            let id = key_id(&key);
            key.public_tags
                .add(ENCRYPTED_DATA_KEY_ID, Header::Str(id))?;
        }
        Ok(key)
    }

    fn decryption_keys(&self, message: &Message) -> Res<Vec<Key>> {
        Ok(match message.headers.encrypted_data_key_id() {
            Some(id) => self
                .keys
                .iter()
                .filter(|k| key_id(k) == id)
                .cloned()
                .collect(),
            None => self.keys.clone(),
        })
    }
}

/// Keys derived from passwords (Rails `DerivedSecretKeyProvider`).
#[derive(Debug, Clone)]
pub struct DerivedSecretKeyProvider(StaticKeyProvider);

impl DerivedSecretKeyProvider {
    /// One key per password, oldest first, derived with `salt`.
    pub fn new<S: AsRef<str>>(passwords: &[S], salt: &str) -> Self {
        Self(StaticKeyProvider::new(
            passwords
                .iter()
                .map(|p| Key::derive_from(p.as_ref(), salt))
                .collect(),
        ))
    }

    /// [`new`](Self::new) with the derivation digest (`config.hash_digest_class`).
    pub fn with_digest<S: AsRef<str>>(
        passwords: &[S],
        salt: &str,
        digest: crate::crypto::Digest,
    ) -> Self {
        Self(StaticKeyProvider::new(
            passwords
                .iter()
                .map(|p| Key::derive_from_with(p.as_ref(), salt, digest))
                .collect(),
        ))
    }

    /// See [`StaticKeyProvider::store_key_references`].
    #[must_use]
    pub fn store_key_references(self, on: bool) -> Self {
        Self(self.0.store_key_references(on))
    }
}

impl KeyProvider for DerivedSecretKeyProvider {
    fn encryption_key(&self) -> Res<Key> {
        self.0.encryption_key()
    }
    fn decryption_keys(&self, message: &Message) -> Res<Vec<Key>> {
        self.0.decryption_keys(message)
    }
}

/// The key provider of deterministic attributes: one derived key, which cannot be rotated
/// (Rails `DeterministicKeyProvider`).
#[derive(Debug, Clone)]
pub struct DeterministicKeyProvider(DerivedSecretKeyProvider);

impl DeterministicKeyProvider {
    /// A `Configuration` error for more than one password: a rotated key would change the
    /// ciphertext of equal text, and equality queries would stop matching.
    pub fn new<S: AsRef<str>>(passwords: &[S], salt: &str) -> Res<Self> {
        if passwords.len() > 1 {
            return Err(EncryptionError::new(
                "Deterministic encryption keys can't be rotated",
            ));
        }
        Ok(Self(DerivedSecretKeyProvider::new(passwords, salt)))
    }

    /// [`new`](Self::new) with the derivation digest.
    pub fn with_digest<S: AsRef<str>>(
        passwords: &[S],
        salt: &str,
        digest: crate::crypto::Digest,
    ) -> Res<Self> {
        if passwords.len() > 1 {
            return Err(EncryptionError::new(
                "Deterministic encryption keys can't be rotated",
            ));
        }
        Ok(Self(DerivedSecretKeyProvider::with_digest(
            passwords, salt, digest,
        )))
    }
}

impl KeyProvider for DeterministicKeyProvider {
    fn encryption_key(&self) -> Res<Key> {
        self.0.encryption_key()
    }
    fn decryption_keys(&self, message: &Message) -> Res<Vec<Key>> {
        self.0.decryption_keys(message)
    }
}

/// A fresh random key for every message, stored in the message encrypted with the primary key
/// (Rails `EnvelopeEncryptionKeyProvider`). Rotating the primary key re-wraps nothing: old
/// messages keep decrypting while their data key still opens with one of the primary keys.
#[derive(Debug, Clone)]
pub struct EnvelopeEncryptionKeyProvider {
    primary: DerivedSecretKeyProvider,
    store_key_references: bool,
}

impl EnvelopeEncryptionKeyProvider {
    /// Primary keys derived from `passwords` (oldest first) with `salt`.
    pub fn new<S: AsRef<str>>(passwords: &[S], salt: &str) -> Self {
        Self {
            primary: DerivedSecretKeyProvider::new(passwords, salt),
            store_key_references: false,
        }
    }

    /// Store the id of the wrapping primary key in each message.
    #[must_use]
    pub fn store_key_references(mut self, on: bool) -> Self {
        self.store_key_references = on;
        self.primary = self.primary.store_key_references(on);
        self
    }

    /// The primary key that wraps new data keys.
    pub fn active_primary_key(&self) -> Res<Key> {
        self.primary
            .0
            .keys
            .last()
            .cloned()
            .ok_or_else(|| EncryptionError::new("no primary key configured"))
    }
}

impl KeyProvider for EnvelopeEncryptionKeyProvider {
    fn encryption_key(&self) -> Res<Key> {
        let primary = self.active_primary_key()?;
        let secret = KeyGenerator::random_key(Cipher::KEY_LEN);
        let wrapped = Cipher::encrypt(&secret, &primary.secret, false)?;
        let mut key = Key::new(secret);
        key.public_tags
            .add(ENCRYPTED_DATA_KEY, Header::Message(Box::new(wrapped)))?;
        if self.store_key_references {
            key.public_tags
                .add(ENCRYPTED_DATA_KEY_ID, Header::Str(key_id(&primary)))?;
        }
        Ok(key)
    }

    fn decryption_keys(&self, message: &Message) -> Res<Vec<Key>> {
        let Some(Header::Message(wrapped)) = message.headers.get(ENCRYPTED_DATA_KEY) else {
            return Ok(Vec::new());
        };
        let primaries = self.primary.decryption_keys(message)?;
        let secrets: Vec<&[u8]> = primaries.iter().map(|k| k.secret.as_slice()).collect();
        Ok(vec![Key::new(Cipher::decrypt(wrapped, &secrets)?)])
    }
}

#[doc(hidden)]
/// Encrypt `clear` with the provider's encryption key.
pub fn encrypt_with(
    content: &dyn ContentCodec,
    provider: &dyn KeyProvider,
    clear: &[u8],
    deterministic: bool,
) -> Res<String> {
    let key = provider.encryption_key()?;
    Ok(JsonSerializer::dump(&content.encrypt_message(
        clear,
        &key,
        deterministic,
    )?))
}

#[doc(hidden)]
/// Decrypt a stored message with the keys the provider offers for it.
pub fn decrypt_with(
    content: &dyn ContentCodec,
    provider: &dyn KeyProvider,
    stored: &str,
) -> Res<Vec<u8>> {
    let message = JsonSerializer::load(stored).map_err(EncryptionError::decrypting)?;
    open_with(content, provider, &message)
}

/// The clear bytes of `message`, with the keys the provider offers for it.
pub(crate) fn open_with(
    content: &dyn ContentCodec,
    provider: &dyn KeyProvider,
    message: &Message,
) -> Res<Vec<u8>> {
    let keys = provider.decryption_keys(message)?;
    if keys.is_empty() {
        return Err(EncryptionError::of(
            ErrorKind::Decryption,
            "no key matches this message",
        ));
    }
    content.decrypt_message(message, &keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_id_is_the_start_of_the_sha1_of_the_secret() {
        // FIPS 180's example: SHA-1("abc") is a9993e36..., SHA-256("abc") is ba7816bf...
        let mut key = Key::derive_from("password", "salt");
        key.secret = b"abc".to_vec();
        assert_eq!(key_id(&key), "a999");
    }
}
