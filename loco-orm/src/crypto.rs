//! The encryption primitives (Rails `ActiveRecord::Encryption::{Cipher, Key, KeyGenerator,
//! Message, Properties, MessageSerializer, Encryptor, NullEncryptor, EncryptingOnlyEncryptor,
//! ReadOnlyNullEncryptor}`). [`crate::encryption`] builds the column type on top.
//!
//! Everything here works on bytes and keys passed in; the key *source* (key providers) is a
//! separate seam.

use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::{AeadInPlace, KeyInit as AeadKeyInit, OsRng};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use sha2::{Sha256, Sha512};
use std::io::{Read, Write};

/// The error classes of `ActiveRecord::Encryption::Errors`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// `Errors::Decryption`: wrong key, tampered or malformed data.
    Decryption,
    /// `Errors::Encryption`.
    Encryption,
    /// `Errors::Configuration` and `ArgumentError` for a bad key length or option.
    Configuration,
    /// `Errors::EncryptedContentIntegrity`: a header overridden or a bad header type.
    EncryptedContentIntegrity,
    /// `Errors::Encoding`: text that is not valid JSON or base64 where a message is parsed
    /// (`MessageSerializer#load`); the encryptor turns it into `Decryption`.
    Encoding,
}

/// A key that cannot be used, or a value that cannot be encrypted or decrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptionError {
    kind: ErrorKind,
    message: String,
}

impl EncryptionError {
    /// An error of `kind` with `message`.
    #[must_use]
    pub fn of(kind: ErrorKind, message: &str) -> Self {
        Self {
            kind,
            message: message.to_owned(),
        }
    }
    /// A configuration error (`Errors::Configuration`) with `message`.
    #[must_use]
    pub fn new(message: &str) -> Self {
        Self::of(ErrorKind::Configuration, message)
    }
    /// Rails `Encryptor#decrypt` rescues `Errors::Encoding` and raises `Errors::Decryption`.
    #[must_use]
    pub fn decrypting(self) -> Self {
        if self.kind == ErrorKind::Encoding {
            Self::of(ErrorKind::Decryption, &self.message)
        } else {
            self
        }
    }
    /// Which Rails error class this is.
    #[must_use]
    pub const fn kind(&self) -> ErrorKind {
        self.kind
    }
}

impl std::fmt::Display for EncryptionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for EncryptionError {}

/// A result of this module.
pub type Res<T> = std::result::Result<T, EncryptionError>;

// ---- Properties and Message ---------------------------------------------------------------

/// A header value: the types Rails allows (`String`, `Integer`, `Float`, `true`/`false`, `nil`, a nested
/// [`Message`]), plus raw bytes for the IV and the tag.
#[derive(Debug, Clone, PartialEq)]
pub enum Header {
    /// Text.
    Str(String),
    /// A boolean.
    Bool(bool),
    /// An integer.
    Int(i64),
    /// A finite number with a fraction (Rails `Float`).
    Float(f64),
    /// No value (Rails `nil`).
    Null,
    /// Binary data, base64 on the wire.
    Bytes(Vec<u8>),
    /// A message nested in a header (one level only).
    Message(Box<Message>),
}

impl From<&str> for Header {
    fn from(v: &str) -> Self {
        Self::Str(v.to_owned())
    }
}
impl From<bool> for Header {
    fn from(v: bool) -> Self {
        Self::Bool(v)
    }
}
impl From<f64> for Header {
    fn from(v: f64) -> Self {
        Self::Float(v)
    }
}
impl From<i64> for Header {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

/// The header names with a getter (Rails `Properties::DEFAULT_PROPERTIES`).
pub const IV: &str = "iv";
/// The authentication tag.
pub const AUTH_TAG: &str = "at";
/// The encrypted data key (envelope providers).
pub const ENCRYPTED_DATA_KEY: &str = "k";
/// The encrypted data key id.
pub const ENCRYPTED_DATA_KEY_ID: &str = "i";
/// Set when the payload is compressed.
pub const COMPRESSED: &str = "c";
/// The payload's original encoding.
pub const ENCODING: &str = "e";

const BINARY_HEADERS: [&str; 2] = [IV, AUTH_TAG];

/// A hash of headers that cannot be overridden once set (Rails `Properties`). Headers keep the
/// order they were added in, as a Ruby hash does, so the JSON text equals Rails' byte for byte
/// (`iv` before `at`; deterministic queries compare that text).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Properties(Vec<(String, Header)>);

impl Properties {
    /// An empty set.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Add one header. Setting a name twice is `EncryptedContentIntegrity`.
    pub fn add(&mut self, name: &str, value: impl Into<Header>) -> Res<()> {
        if self.contains(name) {
            return Err(EncryptionError::of(
                ErrorKind::EncryptedContentIntegrity,
                &format!("Properties can't be overridden: {name}"),
            ));
        }
        self.0.push((name.to_owned(), value.into()));
        Ok(())
    }
    /// Add every header of `other`.
    pub fn add_all(&mut self, other: &Self) -> Res<()> {
        for (k, v) in &other.0 {
            self.add(k, v.clone())?;
        }
        Ok(())
    }
    /// A header by name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Header> {
        self.0.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }
    /// Whether a header is set.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        self.0.iter().any(|(k, _)| k == name)
    }
    /// The number of headers.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.0.len()
    }
    /// No headers.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// The header names.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(k, _)| k.as_str())
    }
    fn bytes(&self, name: &str) -> Option<&[u8]> {
        match self.get(name) {
            Some(Header::Bytes(b)) => Some(b),
            _ => None,
        }
    }
    /// The initialization vector.
    #[must_use]
    pub fn iv(&self) -> Option<&[u8]> {
        self.bytes(IV)
    }
    /// The authentication tag.
    #[must_use]
    pub fn auth_tag(&self) -> Option<&[u8]> {
        self.bytes(AUTH_TAG)
    }
    /// The encrypted data key of an envelope: a nested [`Message`] ([`Header::Message`]).
    #[must_use]
    pub fn encrypted_data_key(&self) -> Option<&Header> {
        self.get(ENCRYPTED_DATA_KEY)
    }
    /// The encrypted data key id.
    #[must_use]
    pub fn encrypted_data_key_id(&self) -> Option<&str> {
        match self.get(ENCRYPTED_DATA_KEY_ID) {
            Some(Header::Str(s)) => Some(s),
            _ => None,
        }
    }
    /// Whether the payload is compressed.
    #[must_use]
    pub fn compressed(&self) -> bool {
        matches!(self.get(COMPRESSED), Some(Header::Bool(true)))
    }
}

/// An encrypted payload and its headers (Rails `Message`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Message {
    /// The ciphertext (`None` is a nil payload).
    pub payload: Option<Vec<u8>>,
    /// The headers.
    pub headers: Properties,
}

impl Message {
    /// A message with a payload and no headers.
    #[must_use]
    pub fn new(payload: Option<Vec<u8>>) -> Self {
        Self {
            payload,
            headers: Properties::new(),
        }
    }
    /// Add a header (it cannot override one).
    pub fn add_header(&mut self, name: &str, value: impl Into<Header>) -> Res<()> {
        self.headers.add(name, value)
    }
    /// Add several headers.
    pub fn add_headers(&mut self, headers: &Properties) -> Res<()> {
        self.headers.add_all(headers)
    }
}

// ---- Serializer -----------------------------------------------------------------------------

/// The JSON message format `{"p": <b64>, "h": {...}}` (Rails `MessageSerializer`).
pub struct JsonSerializer;

impl JsonSerializer {
    /// The JSON text of a message.
    #[must_use]
    pub fn dump(message: &Message) -> String {
        // The base64 of the payload, and room for the headers a message mostly has.
        let payload = message.payload.as_ref().map_or(0, Vec::len);
        let mut out = String::with_capacity(payload.div_ceil(3) * 4 + 96);
        Self::write(&mut out, message);
        out
    }

    fn write(out: &mut String, message: &Message) {
        // Rails `message_to_json`: `p` and `h` are always present (`p` is null without a payload).
        out.push_str("{\"p\":");
        match &message.payload {
            Some(payload) => Self::write_base64(out, payload),
            None => out.push_str("null"),
        }
        out.push_str(",\"h\":{");
        for (i, (name, header)) in message.headers.0.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            Self::write_text(out, name);
            out.push(':');
            match header {
                Header::Str(text) => Self::write_text(out, text),
                Header::Bool(on) => out.push_str(if *on { "true" } else { "false" }),
                Header::Int(n) => out.push_str(&n.to_string()),
                // JSON has no infinity and no NaN: `null`, as serde_json writes them.
                Header::Float(n) => out.push_str(&serde_json::Value::from(*n).to_string()),
                Header::Null => out.push_str("null"),
                Header::Bytes(bytes) => Self::write_base64(out, bytes),
                Header::Message(inner) => Self::write(out, inner),
            }
        }
        out.push_str("}}");
    }

    fn write_base64(out: &mut String, bytes: &[u8]) {
        out.push('"');
        B64.encode_string(bytes, out);
        out.push('"');
    }

    fn write_text(out: &mut String, text: &str) {
        if text.bytes().all(|b| b >= b' ' && b != b'"' && b != b'\\') {
            out.push('"');
            out.push_str(text);
            out.push('"');
        } else {
            out.push_str(&serde_json::Value::from(text).to_string());
        }
    }

    /// Parse a message. Malformed JSON or base64 is an `Encoding` error, any other shape that is not a
    /// message a `Decryption` one.
    pub fn load(text: &str) -> Res<Message> {
        let v: serde_json::Value = serde_json::from_str(text)
            .map_err(|_| EncryptionError::of(ErrorKind::Encoding, "not a JSON message"))?;
        Self::parse(&v, 0)
    }

    /// One header of a JSON message: binary ones are base64, a nested object is a message (one level deep).
    fn parse_header(k: &str, val: &serde_json::Value, depth: usize) -> Res<Header> {
        let bad = |m: &str| EncryptionError::of(ErrorKind::Decryption, m);
        let enc = |m: &str| EncryptionError::of(ErrorKind::Encoding, m);
        Ok(match val {
            serde_json::Value::String(s) if BINARY_HEADERS.contains(&k) => {
                Header::Bytes(B64.decode(s).map_err(|_| enc("header is not base64"))?)
            }
            serde_json::Value::String(s) => Header::Str(s.clone()),
            serde_json::Value::Bool(b) => Header::Bool(*b),
            serde_json::Value::Null => Header::Null,
            serde_json::Value::Number(n) => match (n.as_i64(), n.as_f64()) {
                (Some(int), _) => Header::Int(int),
                (None, Some(float)) => Header::Float(float),
                (None, None) => return Err(bad("header is not a number")),
            },
            serde_json::Value::Object(_) if depth == 0 => {
                Header::Message(Box::new(Self::parse(val, depth + 1)?))
            }
            _ => return Err(bad("unsupported header type or nesting")),
        })
    }

    fn parse(v: &serde_json::Value, depth: usize) -> Res<Message> {
        let bad = |m: &str| EncryptionError::of(ErrorKind::Decryption, m);
        let enc = |m: &str| EncryptionError::of(ErrorKind::Encoding, m);
        let obj = v.as_object().ok_or_else(|| bad("not a message object"))?;
        // Rails `validate_message_data_format`: a hash must have the `p` key; other keys are ignored.
        if !obj.contains_key("p") {
            return Err(bad("Invalid data format: hash without payload"));
        }
        let payload = match obj.get("p") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(s)) => {
                Some(B64.decode(s).map_err(|_| enc("payload is not base64"))?)
            }
            Some(_) => return Err(bad("payload must be a string")),
        };
        let mut message = Message::new(payload);
        if let Some(h) = obj.get("h") {
            let h = h
                .as_object()
                .ok_or_else(|| bad("headers must be an object"))?;
            for (k, val) in h {
                message.headers.add(k, Self::parse_header(k, val, depth)?)?;
            }
        }
        Ok(message)
    }
}

// ---- Keys -------------------------------------------------------------------------------------

/// A secret and the public tags stored with the data it encrypts (Rails `Key`).
#[derive(Clone, PartialEq)]
pub struct Key {
    /// The secret bytes (`Cipher::KEY_LEN` for AES-256).
    pub secret: Vec<u8>,
    /// Headers written into every message this key encrypts.
    pub public_tags: Properties,
}

/// Without the secret.
impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Key")
            .field("public_tags", &self.public_tags)
            .finish_non_exhaustive()
    }
}

impl Key {
    /// [`Key::derive_from`] with the configured digest (Rails `Key.derive_from` goes through
    /// `ActiveRecord::Encryption.key_generator`, which uses `config.hash_digest_class`).
    #[must_use]
    pub fn derive_from_with(password: &str, salt: &str, digest: Digest) -> Self {
        Self::new(KeyGenerator::new(salt, digest).derive_key_from(password, Cipher::KEY_LEN))
    }
    /// A key with no tags.
    #[must_use]
    pub fn new(secret: Vec<u8>) -> Self {
        Self {
            secret,
            public_tags: Properties::new(),
        }
    }
    /// A key whose secret is derived from a password (Rails `Key.derive_from`), with SHA-256:
    /// the `hash_digest_class` of a Rails app on `load_defaults` 7.1 or later
    /// (`railties/lib/rails/application/configuration.rb:288`). The framework's own default,
    /// for an app with no `load_defaults`, is SHA-1 (`encryption/config.rb:58`): derive with
    /// `KeyGenerator::new(salt, Digest::Sha1)`.
    #[must_use]
    pub fn derive_from(password: &str, salt: &str) -> Self {
        Self::new(
            KeyGenerator::new(salt, Digest::Sha256).derive_key_from(password, Cipher::KEY_LEN),
        )
    }
}

/// The digest of the derivation (`config.hash_digest_class`). In a configuration it is spelled
/// `sha1`, `sha256` or `sha512`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Digest {
    /// SHA-1 (Rails' `hash_digest_class` default, `encryption/config.rb:58`).
    Sha1,
    /// SHA-256.
    Sha256,
    /// SHA-512.
    Sha512,
}

/// Random and derived keys (Rails `KeyGenerator`).
pub struct KeyGenerator {
    salt: String,
    digest: Digest,
}

impl KeyGenerator {
    /// A generator deriving with `salt` and `digest`.
    #[must_use]
    pub fn new(salt: &str, digest: Digest) -> Self {
        Self {
            salt: salt.to_owned(),
            digest,
        }
    }
    /// `len` random bytes.
    #[must_use]
    pub fn random_key(len: usize) -> Vec<u8> {
        let mut out = vec![0; len];
        OsRng.fill_bytes(&mut out);
        out
    }
    /// `len` random bytes as lowercase hex (`2 * len` characters).
    #[must_use]
    pub fn random_hex_key(len: usize) -> String {
        Self::random_key(len)
            .iter()
            .fold(String::new(), |mut hex, b| {
                let _ = std::fmt::Write::write_fmt(&mut hex, format_args!("{b:02x}"));
                hex
            })
    }
    /// A `len`-byte key from a password: PBKDF2-HMAC with 2^16 iterations, as Rails'
    /// `ActiveSupport::KeyGenerator#generate_key` (`active_support/key_generator.rb`), so a
    /// key derived here equals the one Rails derives from the same password and salt.
    #[must_use]
    pub fn derive_key_from(&self, password: &str, len: usize) -> Vec<u8> {
        let (p, s) = (password.as_bytes(), self.salt.as_bytes());
        match self.digest {
            Digest::Sha1 => pbkdf2::<Hmac<Sha1>>(p, s, KEY_ITERATIONS, len),
            Digest::Sha256 => pbkdf2::<Hmac<Sha256>>(p, s, KEY_ITERATIONS, len),
            Digest::Sha512 => pbkdf2::<Hmac<Sha512>>(p, s, KEY_ITERATIONS, len),
        }
    }
}

/// `ActiveSupport::KeyGenerator`'s iteration count (`2**16`).
const KEY_ITERATIONS: u32 = 1 << 16;

/// PBKDF2 (RFC 8018) over the HMAC `M`, as `OpenSSL::PKCS5.pbkdf2_hmac`.
pub(crate) fn pbkdf2<M: Mac + KeyInit + Clone>(
    password: &[u8],
    salt: &[u8],
    iterations: u32,
    len: usize,
) -> Vec<u8> {
    // A key of any length is valid for HMAC.
    let Ok(base) = <M as KeyInit>::new_from_slice(password) else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(len);
    let mut block = 1_u32;
    while out.len() < len {
        let mut mac = base.clone();
        mac.update(salt);
        mac.update(&block.to_be_bytes());
        let mut u = mac.finalize().into_bytes();
        let mut t = u.clone();
        for _ in 1..iterations {
            let mut mac = base.clone();
            mac.update(&u);
            u = mac.finalize().into_bytes();
            for (a, b) in t.iter_mut().zip(u.iter()) {
                *a ^= *b;
            }
        }
        out.extend_from_slice(&t);
        block += 1;
    }
    out.truncate(len);
    out
}

// ---- Cipher -----------------------------------------------------------------------------------

/// AES-256-GCM (Rails `Cipher::Aes256Gcm`). It holds no key (each call takes one), so its `Debug`
/// is the bare name: nothing secret can show (Rails' `inspect does not show secrets`).
#[derive(Debug, Clone, Copy, Default)]
pub struct Cipher;

type HmacSha256 = Hmac<Sha256>;

impl Cipher {
    /// The key length in bytes.
    pub const KEY_LEN: usize = 32;
    /// The IV length in bytes.
    pub const IV_LEN: usize = 12;

    /// The IV length (`Cipher#iv_length`).
    #[must_use]
    pub const fn iv_length() -> usize {
        Self::IV_LEN
    }

    fn cipher(key: &[u8]) -> Res<Aes256Gcm> {
        Aes256Gcm::new_from_slice(key)
            .map_err(|_| EncryptionError::new("key must be 32 bytes long"))
    }

    /// Encrypt. Deterministic: the IV is the HMAC of the clear text, so equal input gives equal
    /// ciphertext; otherwise it is random.
    pub fn encrypt(clear: &[u8], key: &[u8], deterministic: bool) -> Res<Message> {
        let cipher = Self::cipher(key)?;
        let mut iv = [0u8; Self::IV_LEN];
        if deterministic {
            let mut mac = <HmacSha256 as KeyInit>::new_from_slice(key)
                .map_err(|_| EncryptionError::new("key must be 32 bytes long"))?;
            mac.update(clear);
            iv.copy_from_slice(&mac.finalize().into_bytes()[..Self::IV_LEN]);
        } else {
            OsRng.fill_bytes(&mut iv);
        }
        let mut buf = clear.to_vec();
        let tag = cipher
            .encrypt_in_place_detached(Nonce::from_slice(&iv), b"", &mut buf)
            .map_err(|_| EncryptionError::of(ErrorKind::Encryption, "encryption failed"))?;
        let mut message = Message::new(Some(buf));
        message.add_header(IV, Header::Bytes(iv.to_vec()))?;
        message.add_header(AUTH_TAG, Header::Bytes(tag.to_vec()))?;
        Ok(message)
    }

    /// Decrypt with the first of `keys` that authenticates.
    pub fn decrypt(message: &Message, keys: &[&[u8]]) -> Res<Vec<u8>> {
        let bad = |m: &str| EncryptionError::of(ErrorKind::Decryption, m);
        let payload = message
            .payload
            .as_ref()
            .ok_or_else(|| bad("message has no payload"))?;
        let iv: [u8; Self::IV_LEN] = message
            .headers
            .iv()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| bad("message has no valid iv"))?;
        let tag: [u8; 16] = message
            .headers
            .auth_tag()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| bad("message has no valid authentication tag"))?;
        let mut buf = Vec::with_capacity(payload.len());
        for key in keys {
            let Ok(cipher) = Self::cipher(key) else {
                continue;
            };
            buf.clear();
            buf.extend_from_slice(payload);
            if cipher
                .decrypt_in_place_detached(Nonce::from_slice(&iv), b"", &mut buf, (&tag).into())
                .is_ok()
            {
                return Ok(buf);
            }
        }
        Err(bad("could not decrypt with any of the keys"))
    }
}

// ---- Compression ------------------------------------------------------------------------------

/// How a payload is compressed (`config.compressor`).
pub trait Compressor {
    /// Compress.
    fn deflate(data: &[u8]) -> Vec<u8>;
    /// Decompress.
    fn inflate(data: &[u8]) -> Res<Vec<u8>>;
}

/// Zlib, the Rails default.
pub struct Zlib;

impl Compressor for Zlib {
    fn deflate(data: &[u8]) -> Vec<u8> {
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        // Writing to a Vec cannot fail.
        let _ = enc.write_all(data);
        enc.finish().unwrap_or_default()
    }
    fn inflate(data: &[u8]) -> Res<Vec<u8>> {
        let mut out = Vec::new();
        flate2::read::ZlibDecoder::new(data)
            .read_to_end(&mut out)
            .map_err(|_| EncryptionError::of(ErrorKind::Decryption, "payload is not compressed"))?;
        Ok(out)
    }
}

/// Payloads longer than this are compressed (Rails `Encryptor::THRESHOLD`).
pub const COMPRESSION_THRESHOLD: usize = 140;

// ---- Encryptors -------------------------------------------------------------------------------

/// What `encrypts` calls: text in, a serialized message out, and back.
pub trait TextEncryptor {
    /// Encrypt `clear` with `key`.
    fn encrypt(&self, clear: &[u8], key: &Key, deterministic: bool) -> Res<String>;
    /// Decrypt `text` with the first matching key.
    fn decrypt(&self, text: &str, keys: &[Key]) -> Res<Vec<u8>>;
    /// Whether `text` is an encrypted message.
    fn encrypted(&self, text: &str) -> bool;
}

/// The real encryptor: AES-256-GCM, optional compression, JSON messages (Rails `Encryptor`).
pub struct ContentEncryptor<C: Compressor = Zlib> {
    compress: bool,
    _compressor: std::marker::PhantomData<C>,
}

impl<C: Compressor> ContentEncryptor<C> {
    /// An encryptor that compresses payloads over the threshold when `compress`.
    #[must_use]
    pub const fn new(compress: bool) -> Self {
        Self {
            compress,
            _compressor: std::marker::PhantomData,
        }
    }

    /// The message for `clear`, with the key's public tags in its headers.
    pub fn encrypt_message(&self, clear: &[u8], key: &Key, deterministic: bool) -> Res<Message> {
        let mut message = if self.compress && clear.len() > COMPRESSION_THRESHOLD {
            let mut message = Cipher::encrypt(&C::deflate(clear), &key.secret, deterministic)?;
            message.add_header(COMPRESSED, true)?;
            message
        } else {
            Cipher::encrypt(clear, &key.secret, deterministic)?
        };
        message.add_headers(&key.public_tags)?;
        Ok(message)
    }

    /// The clear bytes of a message.
    pub fn decrypt_message(&self, message: &Message, keys: &[Key]) -> Res<Vec<u8>> {
        let secrets: Vec<&[u8]> = keys.iter().map(|k| k.secret.as_slice()).collect();
        let data = Cipher::decrypt(message, &secrets)?;
        if message.headers.compressed() {
            C::inflate(&data)
        } else {
            Ok(data)
        }
    }
}

#[doc(hidden)]
/// What a key provider's key is used with: build a message from clear bytes, open one, and tell
/// whether a stored text is one. [`ContentEncryptor`] is the implementation, with the
/// compressor `C`.
pub trait ContentCodec {
    /// The message for `clear`.
    fn encrypt_message(&self, clear: &[u8], key: &Key, deterministic: bool) -> Res<Message>;
    /// The clear bytes of `message`.
    fn decrypt_message(&self, message: &Message, keys: &[Key]) -> Res<Vec<u8>>;
    /// Whether `text` is an encrypted message.
    fn is_message(&self, text: &str) -> bool;
    /// The compressor in use (Rails `encryptor.compressor`), as its type.
    fn compressor_id(&self) -> std::any::TypeId;
    /// Whether payloads over the threshold are compressed (Rails `encryptor.compress?`).
    fn compress(&self) -> bool;
}

impl<C: Compressor + 'static> ContentCodec for ContentEncryptor<C> {
    fn encrypt_message(&self, clear: &[u8], key: &Key, deterministic: bool) -> Res<Message> {
        Self::encrypt_message(self, clear, key, deterministic)
    }
    fn decrypt_message(&self, message: &Message, keys: &[Key]) -> Res<Vec<u8>> {
        Self::decrypt_message(self, message, keys)
    }
    fn is_message(&self, text: &str) -> bool {
        TextEncryptor::encrypted(self, text)
    }
    fn compressor_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<C>()
    }
    fn compress(&self) -> bool {
        self.compress
    }
}

impl<C: Compressor> TextEncryptor for ContentEncryptor<C> {
    fn encrypt(&self, clear: &[u8], key: &Key, deterministic: bool) -> Res<String> {
        Ok(JsonSerializer::dump(&self.encrypt_message(
            clear,
            key,
            deterministic,
        )?))
    }
    fn decrypt(&self, text: &str, keys: &[Key]) -> Res<Vec<u8>> {
        self.decrypt_message(
            &JsonSerializer::load(text).map_err(EncryptionError::decrypting)?,
            keys,
        )
    }
    fn encrypted(&self, text: &str) -> bool {
        JsonSerializer::load(text).is_ok()
    }
}

/// Passes data through both ways (Rails `NullEncryptor`, `encryption: false`).
pub struct NullEncryptor;

impl TextEncryptor for NullEncryptor {
    fn encrypt(&self, clear: &[u8], _: &Key, _: bool) -> Res<String> {
        String::from_utf8(clear.to_vec())
            .map_err(|_| EncryptionError::of(ErrorKind::Encryption, "not UTF-8"))
    }
    fn decrypt(&self, text: &str, _: &[Key]) -> Res<Vec<u8>> {
        Ok(text.as_bytes().to_vec())
    }
    fn encrypted(&self, _: &str) -> bool {
        false
    }
}

/// Encrypts, and returns data it is asked to decrypt as is (Rails `EncryptingOnlyEncryptor`).
pub struct EncryptingOnly<C: Compressor = Zlib>(pub ContentEncryptor<C>);

impl<C: Compressor> TextEncryptor for EncryptingOnly<C> {
    fn encrypt(&self, clear: &[u8], key: &Key, deterministic: bool) -> Res<String> {
        self.0.encrypt(clear, key, deterministic)
    }
    fn decrypt(&self, text: &str, _: &[Key]) -> Res<Vec<u8>> {
        Ok(text.as_bytes().to_vec())
    }
    fn encrypted(&self, text: &str) -> bool {
        TextEncryptor::encrypted(&self.0, text)
    }
}

/// Returns data to decrypt as is, and refuses to encrypt (Rails `ReadOnlyNullEncryptor`).
pub struct ReadOnlyNull;

impl TextEncryptor for ReadOnlyNull {
    fn encrypt(&self, _: &[u8], _: &Key, _: bool) -> Res<String> {
        Err(EncryptionError::of(
            ErrorKind::Encryption,
            "This encryptor is read-only",
        ))
    }
    fn decrypt(&self, text: &str, _: &[Key]) -> Res<Vec<u8>> {
        Ok(text.as_bytes().to_vec())
    }
    fn encrypted(&self, _: &str) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_json_text_of_a_message_is_escaped() {
        let mut inner = Message::new(None);
        inner.add_header("i", 3).unwrap();
        let mut message = Message::new(Some(b"pay".to_vec()));
        message.add_header(IV, Header::Bytes(vec![1, 2])).unwrap();
        message
            .add_header("a\"b", "c\\d\n\u{1}\u{7f}\u{e9}")
            .unwrap();
        message.add_header(COMPRESSED, true).unwrap();
        message
            .add_header("k", Header::Message(Box::new(inner)))
            .unwrap();
        let text = JsonSerializer::dump(&message);
        let expected = serde_json::json!({
            "p": "cGF5",
            "h": {
                "iv": "AQI=",
                "a\"b": "c\\d\n\u{1}\u{7f}\u{e9}",
                "c": true,
                "k": {"p": null, "h": {"i": 3}},
            },
        });
        assert_eq!(text, expected.to_string());
        assert_eq!(JsonSerializer::load(&text).unwrap(), message);
        assert_eq!(
            JsonSerializer::dump(&Message::new(None)),
            r#"{"p":null,"h":{}}"#
        );
    }

    fn hex(bytes: &[u8]) -> String {
        use std::fmt::Write as _;
        bytes.iter().fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
    }

    /// RFC 6070, section 2, without the vector of 16777216 iterations.
    #[test]
    fn pbkdf2_sha1_gives_the_published_keys() {
        let vectors: [(&[u8], &[u8], u32, usize, &str); 5] = [
            (
                b"password",
                b"salt",
                1,
                20,
                "0c60c80f961f0e71f3a9b524af6012062fe037a6",
            ),
            (
                b"password",
                b"salt",
                2,
                20,
                "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957",
            ),
            (
                b"password",
                b"salt",
                4096,
                20,
                "4b007901b765489abead49d926f721d065a429c1",
            ),
            (
                b"passwordPASSWORDpassword",
                b"saltSALTsaltSALTsaltSALTsaltSALTsalt",
                4096,
                25,
                "3d2eec4fe41c849b80c8d83662c0e44a8b291a964cf2f07038",
            ),
            (
                b"pass\0word",
                b"sa\0lt",
                4096,
                16,
                "56fa6aa75548099dcc37d7f03425e0c3",
            ),
        ];
        for (password, salt, iterations, len, key) in vectors {
            assert_eq!(
                hex(&pbkdf2::<Hmac<Sha1>>(password, salt, iterations, len)),
                key
            );
        }
    }

    /// RFC 7914, section 11.
    #[test]
    fn pbkdf2_sha256_gives_the_published_keys() {
        assert_eq!(
            hex(&pbkdf2::<Hmac<Sha256>>(b"passwd", b"salt", 1, 64)),
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc\
             49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783"
        );
        assert_eq!(
            hex(&pbkdf2::<Hmac<Sha256>>(b"Password", b"NaCl", 80000, 64)),
            "4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56\
             a1d425a1225833549adb841b51c9b3176a272bdebba1d078478f62b397f33c8d"
        );
    }

    /// The `compressed` header is not covered by the tag (Rails adds it after encrypting), but text
    /// never opens as other text when it is added or removed.
    #[test]
    fn text_with_a_changed_compressed_header_does_not_open() {
        let keys = [Key::derive_from("password", "salt")];
        let encryptor = ContentEncryptor::<Zlib>::new(true);
        for clear in ["short".to_owned(), "long enough to compress. ".repeat(20)] {
            let stored = encryptor
                .encrypt(clear.as_bytes(), &keys[0], false)
                .unwrap();
            assert_eq!(encryptor.decrypt(&stored, &keys).unwrap(), clear.as_bytes());
            let mut json: serde_json::Value = serde_json::from_str(&stored).unwrap();
            let headers = json["h"].as_object_mut().unwrap();
            if headers.remove("c").is_none() {
                headers.insert("c".to_owned(), true.into());
            }
            let opened = encryptor.decrypt(&json.to_string(), &keys);
            assert!(opened.is_err() || String::from_utf8(opened.unwrap()).is_err());
        }
    }

    /// A UUID has six fixed bits; a key or an IV made of UUIDs would have them too.
    #[test]
    fn every_bit_of_a_random_key_varies() {
        let (mut ones, mut zeros) = (vec![0u8; 32], vec![0u8; 32]);
        for _ in 0..200 {
            for (i, byte) in KeyGenerator::random_key(32).into_iter().enumerate() {
                ones[i] |= byte;
                zeros[i] |= !byte;
            }
        }
        assert_eq!(ones, [0xff; 32]);
        assert_eq!(zeros, [0xff; 32]);
        assert_eq!(KeyGenerator::random_key(12).len(), 12);
    }
}
