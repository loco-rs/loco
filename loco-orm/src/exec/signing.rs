//! Signed messages: Rails' `ActiveSupport::MessageVerifier`, the `purpose!` markers
//! signed ids use and the [`MessageVerifiers`] registry: process-wide, set once at boot
//! ([`MessageVerifiers::install`]), with an optional per-pool override.
//!
//! A token is `base64url(envelope) "--" hex(HMAC-SHA256(secret, base64url(envelope)))` where the
//! envelope is `{"_rails":{"message": <JSON>, "exp": <RFC 3339 or null>, "pur": <text or null>}}`.
//! The purpose and the expiry are inside the signed bytes. The signature is compared in constant
//! time. The byte format is Loco's own (Rails' Marshal/JSON nesting is not portable); what carries
//! over is behaviour: round trip, rejection by reason, expiry, purpose.

use std::any::TypeId;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use hmac::{Hmac, KeyInit, Mac};
use serde::de::DeserializeOwned;
use serde::Serialize;
use sha2::Sha256;

use crate::error::{Error, Result};
use crate::types::Timestamp;

type HmacSha256 = Hmac<Sha256>;

/// A signing purpose, declared as a type with [`purpose!`](crate::purpose): a purpose is never a
/// stray string, so `find_signed_with(.., Signing::new().purpose::<V2>())` names one that exists.
pub trait Purpose: 'static {
    /// The text signed into the token.
    const NAME: &'static str;
}

/// Declares a [`Purpose`] marker: `purpose!(pub V1 = "v1");`.
#[macro_export]
macro_rules! purpose {
    ($vis:vis $name:ident = $text:literal) => {
        #[derive(Clone, Copy, Debug)]
        $vis struct $name;
        impl $crate::exec::Purpose for $name {
            const NAME: &'static str = $text;
        }
    };
}

/// How long a token lives: Rails' `expires_in:` (from the executor's clock) or `expires_at:`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expiry {
    /// `expires_in: 1.minute`.
    In(Duration),
    /// `expires_at: 1.minute.from_now`.
    At(Timestamp),
}

/// The options of one `signed_id` / `find_signed` call (Rails' `purpose:`, `expires_in:`,
/// `expires_at:` and `on_rotation:`).
#[derive(Clone, Default)]
pub struct Signing {
    pub(crate) purpose: Option<&'static str>,
    pub(crate) expiry: Option<Expiry>,
    pub(crate) on_rotation: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Signing {
    /// No purpose, no expiry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// `purpose: :v1`.
    #[must_use]
    #[allow(clippy::missing_const_for_fn, reason = "signature quoted in tests/ui")]
    pub fn purpose<P: Purpose>(mut self) -> Self {
        self.purpose = Some(P::NAME);
        self
    }

    /// `expires_in: duration`.
    #[must_use]
    pub const fn expires_in(mut self, duration: Duration) -> Self {
        self.expiry = Some(Expiry::In(duration));
        self
    }

    /// `expires_at: time`.
    #[must_use]
    pub const fn expires_at(mut self, time: Timestamp) -> Self {
        self.expiry = Some(Expiry::At(time));
        self
    }

    /// `on_rotation: -> { .. }`: called when the token only verified under a rotated secret.
    #[must_use]
    pub fn on_rotation(mut self, callback: impl Fn() + Send + Sync + 'static) -> Self {
        self.on_rotation = Some(Arc::new(callback));
        self
    }
}

impl std::fmt::Debug for Signing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Signing")
            .field("purpose", &self.purpose)
            .field("expiry", &self.expiry)
            .finish_non_exhaustive()
    }
}

/// Rails' `ActiveSupport::MessageVerifier`: signs a JSON message and checks it again.
#[derive(Clone)]
pub struct MessageVerifier {
    /// The primary secret first, then the rotated ones.
    secrets: Vec<Vec<u8>>,
    on_rotation: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl std::fmt::Debug for MessageVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MessageVerifier")
            .field("secrets", &self.secrets.len())
            .finish_non_exhaustive()
    }
}

fn check_secret(secret: &[u8]) -> Result<()> {
    if secret.is_empty() {
        return Err(Error::Configuration(
            "You must set a secret to use signed IDs".to_owned(),
        ));
    }
    Ok(())
}

impl MessageVerifier {
    /// A verifier signing with `secret`. An empty secret is `Error::Configuration` (Rails raises
    /// `ArgumentError` for a `nil` one).
    pub fn new(secret: impl AsRef<[u8]>) -> Result<Self> {
        let secret = secret.as_ref();
        check_secret(secret)?;
        Ok(Self {
            secrets: vec![secret.to_vec()],
            on_rotation: None,
        })
    }

    /// `rotate(secret)`: also accept tokens an older `secret` signed.
    pub fn rotate(mut self, secret: impl AsRef<[u8]>) -> Result<Self> {
        let secret = secret.as_ref();
        check_secret(secret)?;
        self.secrets.push(secret.to_vec());
        Ok(self)
    }

    /// `on_rotation: -> { .. }`: called whenever a token verified only under a rotated secret.
    #[must_use]
    pub fn on_rotation(mut self, callback: impl Fn() + Send + Sync + 'static) -> Self {
        self.on_rotation = Some(Arc::new(callback));
        self
    }

    /// `generate(value, purpose:, expires_at:)`.
    pub fn generate<T: Serialize + ?Sized>(
        &self,
        value: &T,
        purpose: Option<&str>,
        expires_at: Option<Timestamp>,
    ) -> Result<String> {
        let message = serde_json::to_value(value)
            .map_err(|e| Error::Configuration(format!("signed message is not JSON: {e}")))?;
        let envelope = serde_json::json!({
            "_rails": {
                "message": message,
                "exp": expires_at.map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Micros, true)),
                "pur": purpose,
            }
        });
        let body = base64url_encode(envelope.to_string().as_bytes());
        let mac = sign(&self.secrets[0], body.as_bytes())?;
        Ok(format!("{body}--{}", hex_encode(&mac)))
    }

    /// `verify(token, purpose:)` at `now`: the message, or `Error::InvalidSignature` naming the
    /// reason (`mismatched digest`, `mismatched purpose`, `expired`, `invalid message`).
    pub fn verify<T: DeserializeOwned>(
        &self,
        token: &str,
        purpose: Option<&str>,
        now: Timestamp,
        on_rotation: Option<&(dyn Fn() + Send + Sync)>,
    ) -> Result<T> {
        self.open(token, purpose, now, on_rotation)
            .map_err(Error::InvalidSignature)
    }

    /// `verified(token, purpose:)` at `now`: the message, or `None` for any rejection.
    #[must_use]
    pub fn verified<T: DeserializeOwned>(
        &self,
        token: &str,
        purpose: Option<&str>,
        now: Timestamp,
        on_rotation: Option<&(dyn Fn() + Send + Sync)>,
    ) -> Option<T> {
        self.open(token, purpose, now, on_rotation).ok()
    }

    fn open<T: DeserializeOwned>(
        &self,
        token: &str,
        purpose: Option<&str>,
        now: Timestamp,
        on_rotation: Option<&(dyn Fn() + Send + Sync)>,
    ) -> std::result::Result<T, &'static str> {
        let (position, envelope) = self.verified_envelope(token)?;
        let inner = envelope.get("_rails").ok_or("invalid message")?;
        if inner.get("pur").and_then(serde_json::Value::as_str) != purpose {
            return Err("mismatched purpose");
        }
        check_expiry(inner, now)?;
        let message = inner.get("message").cloned().ok_or("invalid message")?;
        let value = serde_json::from_value(message).map_err(|_| "invalid message")?;
        if position > 0 {
            if let Some(callback) = &self.on_rotation {
                callback();
            }
            if let Some(callback) = on_rotation {
                callback();
            }
        }
        Ok(value)
    }
}

impl MessageVerifier {
    /// The token's signature checked against each secret (the position of the one that matched, as a rotation
    /// shows), and the envelope it signs.
    fn verified_envelope(
        &self,
        token: &str,
    ) -> std::result::Result<(usize, serde_json::Value), &'static str> {
        const DIGEST: &str = "mismatched digest";
        let (body, signature) = token.rsplit_once("--").ok_or(DIGEST)?;
        let signature = hex_decode(signature).ok_or(DIGEST)?;
        let position = self
            .secrets
            .iter()
            .position(|secret| verify_signature(secret, body.as_bytes(), &signature))
            .ok_or(DIGEST)?;
        let bytes = base64url_decode(body).ok_or("invalid message")?;
        let envelope = serde_json::from_slice(&bytes).map_err(|_| "invalid message")?;
        Ok((position, envelope))
    }
}

/// `Err("expired")` when the envelope carries an `exp` that `now` has reached.
fn check_expiry(
    inner: &serde_json::Value,
    now: Timestamp,
) -> std::result::Result<(), &'static str> {
    if let Some(text) = inner.get("exp").and_then(serde_json::Value::as_str) {
        let expires = chrono::DateTime::parse_from_rfc3339(text).map_err(|_| "invalid message")?;
        if now >= expires {
            return Err("expired");
        }
    }
    Ok(())
}

fn mac_for(secret: &[u8]) -> Result<HmacSha256> {
    <HmacSha256 as KeyInit>::new_from_slice(secret)
        .map_err(|_| Error::Configuration("the signing secret has an unusable length".to_owned()))
}

fn sign(secret: &[u8], data: &[u8]) -> Result<Vec<u8>> {
    let mut mac = mac_for(secret)?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

/// Constant time (`Mac::verify_slice`).
fn verify_signature(secret: &[u8], data: &[u8], signature: &[u8]) -> bool {
    match mac_for(secret) {
        Ok(mut mac) => {
            mac.update(data);
            mac.verify_slice(signature).is_ok()
        }
        Err(_) => false,
    }
}

const URL_SAFE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(URL_SAFE[((n >> shift) & 63) as usize]));
            }
        }
    }
    out
}

fn base64url_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0;
    for byte in text.bytes() {
        let value = URL_SAFE.iter().position(|b| *b == byte)?;
        buffer = ((buffer << 6) | u32::try_from(value).ok()?) & 0xff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((buffer >> bits) & 0xff).ok()?);
        }
    }
    // A single leftover sextet cannot be a byte, and the leftover bits of the last character
    // must be zero: one byte string has one spelling.
    let canonical = buffer & ((1u32 << bits) - 1) == 0;
    (text.len() % 4 != 1 && canonical).then_some(out)
}

fn hex_encode(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    // Only the lower-case digits `hex_encode` writes, so one MAC has one spelling. Rails compares
    // the digest as text and refuses upper case too.
    if !text.len().is_multiple_of(2)
        || !text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// The verifiers signed ids and generated tokens use (Rails' `ActiveRecord.message_verifiers`,
/// which holds one verifier per name). Built from one root secret passed in explicitly, never read
/// from the environment. The process-wide set is [`install`](Self::install)ed at boot (Loco does it
/// from `auth.session.secret`, its `secret_key_base`), so signing needs no database; a pool given
/// its own ([`ConnectOptions::message_verifiers`](crate::ConnectOptions::message_verifiers))
/// uses those instead while it is in scope.
#[derive(Clone, Debug, Default)]
pub struct MessageVerifiers {
    signed_id: Option<Arc<MessageVerifier>>,
    token: Option<Arc<MessageVerifier>>,
    per_model: Vec<PerModel>,
}

/// The process-wide verifiers; empty until [`MessageVerifiers::install`].
static PROCESS: RwLock<Option<Arc<MessageVerifiers>>> = RwLock::new(None);

/// What a verifier registry needs to know about a model: its name, whether it is a base model, and
/// the name of its family's base. Implemented for every model by the model layer.
pub trait SignedFamily {
    /// The model's own name.
    fn name_of() -> &'static str;
    /// The model is the root of its family.
    fn is_base() -> bool;
    /// The name of the root of the model's family.
    fn base_name() -> &'static str;
}

/// `Model.signed_id_verifier = v`: Rails' class attribute, which a subclass inherits.
#[derive(Clone, Debug)]
struct PerModel {
    model: TypeId,
    /// The model's name when it is a base model, so its single-table subtypes inherit the verifier.
    family: Option<&'static str>,
    verifier: Arc<MessageVerifier>,
}

impl MessageVerifiers {
    /// Verifiers for signed ids and generated tokens, each keyed by HMAC(root, name) so a
    /// signed id can never pass for a token.
    pub fn new(root: impl AsRef<[u8]>) -> Result<Self> {
        let root = root.as_ref();
        check_secret(root)?;
        Ok(Self {
            signed_id: Some(Arc::new(MessageVerifier::new(sign(
                root,
                b"active_record/signed_id",
            )?)?)),
            token: Some(Arc::new(MessageVerifier::new(sign(
                root,
                b"active_record/token_for",
            )?)?)),
            per_model: Vec::new(),
        })
    }

    /// No verifiers. Given to a pool, it defers to the process-wide set; with none installed
    /// either, `signed_id` and `generate_token_for` answer `Error::Configuration`.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }

    /// `ActiveRecord.message_verifiers = ..`: make these the verifiers of the whole process, used
    /// wherever no pool in scope has its own. Replaces the previous set; a test may call it at any
    /// time (tests of one binary share it, so give them one secret).
    pub fn install(self) {
        *PROCESS.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(self));
    }

    /// The process-wide verifiers ([`install`](Self::install)).
    pub(crate) fn installed() -> Arc<Self> {
        PROCESS
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_default()
    }

    /// Whether any verifier is set (`none()` has none).
    pub(crate) const fn is_empty(&self) -> bool {
        self.signed_id.is_none() && self.token.is_none() && self.per_model.is_empty()
    }

    /// `ActiveRecord::Base.signed_id_verifier = v`: the verifier signed ids use.
    #[must_use]
    pub fn signed_id_verifier(mut self, verifier: MessageVerifier) -> Self {
        self.signed_id = Some(Arc::new(verifier));
        self
    }

    /// `ActiveRecord::Base.generated_token_verifier = v`.
    #[must_use]
    pub fn token_verifier(mut self, verifier: MessageVerifier) -> Self {
        self.token = Some(Arc::new(verifier));
        self
    }

    /// `Model.signed_id_verifier = v` for one model. Like Rails' class attribute, a base model's
    /// verifier is inherited by the subtypes of its single-table family, and a subtype's own
    /// applies to it alone.
    #[must_use]
    pub fn for_model<M: SignedFamily + 'static>(mut self, verifier: MessageVerifier) -> Self {
        let id = TypeId::of::<M>();
        self.per_model.retain(|entry| entry.model != id);
        self.per_model.push(PerModel {
            model: id,
            family: M::is_base().then(M::name_of),
            verifier: Arc::new(verifier),
        });
        self
    }

    /// `ActiveRecord::Base.signed_id_verifier`: the verifier every model without its own uses.
    #[must_use]
    pub fn default_signed_id_verifier(&self) -> Option<Arc<MessageVerifier>> {
        self.signed_id.clone()
    }

    /// `Model.signed_id_verifier`: the model's own verifier, else its base model's, else the
    /// default (`Error::Configuration` when none is set).
    pub fn signed_id_for<M: SignedFamily + 'static>(&self) -> Result<Arc<MessageVerifier>> {
        let id = TypeId::of::<M>();
        let base = M::base_name();
        self.per_model
            .iter()
            .find(|entry| entry.model == id)
            .or_else(|| {
                self.per_model
                    .iter()
                    .find(|entry| entry.family == Some(base))
            })
            .map(|entry| entry.verifier.clone())
            .or_else(|| self.signed_id.clone())
            .ok_or_else(|| {
                Error::Configuration("You must set message verifiers to use signed IDs (MessageVerifiers::install; in a Loco app, auth.session.secret)".to_owned())
            })
    }

    pub(crate) fn token_for(&self) -> Result<Arc<MessageVerifier>> {
        self.token.clone().ok_or_else(|| {
            Error::Configuration(
                "You must set message verifiers to use generated tokens (MessageVerifiers::install; in a Loco app, auth.session.secret)".to_owned(),
            )
        })
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]
mod tests {
    use super::*;

    #[test]
    fn hex_has_one_spelling() {
        assert_eq!(hex_decode("0f"), Some(vec![0x0f]));
        assert_eq!(hex_decode("+f"), None);
        assert_eq!(hex_decode("-f"), None);
        assert_eq!(hex_decode(" f"), None);
        assert_eq!(hex_decode("0F"), None);
    }

    #[test]
    fn base64url_has_one_spelling() {
        assert_eq!(base64url_decode("YQ"), Some(b"a".to_vec()));
        // `R` carries the same byte as `Q` plus a non-zero trailing bit
        assert_eq!(base64url_decode("YR"), None);
        assert_eq!(base64url_decode("YWI"), Some(b"ab".to_vec()));
        assert_eq!(base64url_decode("YWJ"), None);
        assert_eq!(
            base64url_decode(&base64url_encode(b"any bytes \xff")),
            Some(b"any bytes \xff".to_vec())
        );
    }

    #[test]
    fn a_respelled_token_is_refused() {
        let verifier = MessageVerifier::new("s").unwrap();
        let token = verifier.generate(&1, None, None).unwrap();
        let now = chrono::Utc::now();
        let (body, mac) = token.rsplit_once("--").unwrap();
        let upper = format!("{body}--{}", mac.to_uppercase());
        assert_ne!(upper, token);
        assert!(verifier.verify::<i32>(&upper, None, now, None).is_err());
        let plus = format!("{body}--+{}", &mac[1..]);
        assert!(verifier.verify::<i32>(&plus, None, now, None).is_err());
    }

    #[test]
    fn a_token_with_one_character_changed_is_refused() {
        let verifier = MessageVerifier::new("s").unwrap();
        let token = verifier.generate(&1, None, None).unwrap();
        let now = chrono::Utc::now();
        assert!(verifier.verify::<i32>(&token, None, now, None).is_ok());
        for at in 0..token.len() {
            for byte in (0..128_u8).filter(|byte| *byte != token.as_bytes()[at]) {
                let mut changed = token.clone().into_bytes();
                changed[at] = byte;
                let changed = String::from_utf8(changed).unwrap();
                assert!(
                    verifier.verify::<i32>(&changed, None, now, None).is_err(),
                    "{changed:?}"
                );
            }
        }
    }
}
