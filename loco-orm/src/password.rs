//! Secure passwords (D255): Rails' `has_secure_password` digest and `authenticate_by`.
//!
//! A digest column is declared `#[column(secure_password)]` (or `secure_password(cost = n)`),
//! which implements [`SecurePassword`] for the column's type. The digest is PBKDF2-HMAC-SHA256,
//! written `$pbkdf2-sha256$i=<cost>$<salt hex>$<hash hex>`; `cost` is the iteration count.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::error::Result;
use crate::exec::Executor;
use crate::expr::IntoCond;
use crate::model::{Column, Keyed, Model};
use crate::query::Query;
use crate::types::Bind;

type HmacSha256 = Hmac<Sha256>;

/// The iteration count of a `#[column(secure_password)]` without a `cost`.
pub const DEFAULT_COST: u32 = 120_000;

fn pbkdf2(password: &[u8], salt: &[u8], iterations: u32) -> Vec<u8> {
    let Ok(base) = <HmacSha256 as KeyInit>::new_from_slice(password) else {
        return Vec::new();
    };
    let mut first = base.clone();
    first.update(salt);
    first.update(&1_u32.to_be_bytes());
    let mut u = first.finalize().into_bytes().to_vec();
    let mut out = u.clone();
    for _ in 1..iterations.max(1) {
        let mut mac = base.clone();
        mac.update(&u);
        u = mac.finalize().into_bytes().to_vec();
        for (o, b) in out.iter_mut().zip(&u) {
            *o ^= b;
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

/// The digest of `plain` with a fresh random salt.
#[must_use]
pub fn digest(plain: &str, cost: u32) -> String {
    let mut salt = uuid::Uuid::new_v4().into_bytes().to_vec();
    salt.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
    let hash = pbkdf2(plain.as_bytes(), &salt, cost);
    format!("$pbkdf2-sha256$i={cost}${}${}", hex(&salt), hex(&hash))
}

/// Whether `stored` is the digest of `plain` (constant time in the hash).
#[must_use]
pub fn verify(stored: &str, plain: &str) -> bool {
    let mut parts = stored.split('$');
    let (Some(""), Some("pbkdf2-sha256"), Some(params), Some(salt), Some(hash), None) = (
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
        parts.next(),
    ) else {
        return false;
    };
    let Some(cost) = params
        .strip_prefix("i=")
        .and_then(|c| c.parse::<u32>().ok())
    else {
        return false;
    };
    let (Some(salt), Some(expected)) = (unhex(salt), unhex(hash)) else {
        return false;
    };
    let actual = pbkdf2(plain.as_bytes(), &salt, cost);
    actual.len() == expected.len()
        && actual
            .iter()
            .zip(&expected)
            .fold(0_u8, |diff, (a, b)| diff | (a ^ b))
            == 0
}

/// A `String` digest column declared `#[column(secure_password)]` (Rails `has_secure_password`).
pub trait SecurePassword: Column<Type = String> {
    /// The PBKDF2 iteration count.
    const COST: u32;

    /// The digest of `plain`: the value to write to the column (Rails `password=`).
    #[must_use]
    fn digest(self, plain: &str) -> String {
        digest(plain, Self::COST)
    }

    /// Rails `authenticate(password)`: the record when its digest matches, `None` otherwise
    /// (also for a NULL digest).
    fn authenticate<'a>(self, record: &'a Self::Model, plain: &str) -> Option<&'a Self::Model> {
        stored_digest::<Self>(record)
            .is_some_and(|stored| verify(&stored, plain))
            .then_some(record)
    }
}

fn stored_digest<C: Column>(record: &C::Model) -> Option<String> {
    let at = <C::Model as Model>::COLUMNS
        .iter()
        .position(|c| c.name == C::NAME)?;
    match record.__binds().into_iter().nth(at)? {
        Bind::Text(text) => Some(text),
        _ => None,
    }
}

/// A password value: `&str`, `String`, or an `Option` of either. NULL and the empty string are
/// "no password": `authenticate_by` sends no query for them.
pub trait Secret {
    /// The text; `None` for NULL or empty.
    fn secret(&self) -> Option<String>;
}

impl Secret for &str {
    fn secret(&self) -> Option<String> {
        (!self.is_empty()).then(|| (*self).to_owned())
    }
}

impl Secret for String {
    fn secret(&self) -> Option<String> {
        (!self.is_empty()).then(|| self.clone())
    }
}

impl<T: Secret> Secret for Option<T> {
    fn secret(&self) -> Option<String> {
        self.as_ref().and_then(Secret::secret)
    }
}

/// The passwords `authenticate_by` checks; build with [`password`] and [`Passwords::and`].
#[derive(Clone, Debug)]
pub struct Passwords<M: Model> {
    /// `(column position, cost, password)`.
    checks: Vec<(usize, u32, Option<String>)>,
    _model: std::marker::PhantomData<fn() -> M>,
}

/// One password to check against `column` (Rails `authenticate_by(password: ..)`). At least one is
/// required: `authenticate_by` takes this value, so none does not compile (Rails `ArgumentError`).
#[must_use]
pub fn password<C: SecurePassword>(column: C, secret: impl Secret) -> Passwords<C::Model> {
    Passwords {
        checks: Vec::new(),
        _model: std::marker::PhantomData,
    }
    .and(column, secret)
}

impl<M: Model> Passwords<M> {
    /// Another password that must match too (`recovery_password: ..`).
    #[must_use]
    pub fn and<C: SecurePassword<Model = M>>(mut self, _column: C, secret: impl Secret) -> Self {
        let at = M::COLUMNS
            .iter()
            .position(|c| c.name == C::NAME)
            .unwrap_or(0);
        self.checks.push((at, C::COST, secret.secret()));
        self
    }
}

impl<M: Keyed, S> Query<M, S, ()> {
    /// Rails `authenticate_by`: the record the conditions find whose every password matches.
    /// A NULL or empty password answers `None` without a query. A record that is not found
    /// still costs one digest, so the time does not tell whether it exists.
    ///
    /// # Errors
    /// The read failed.
    pub async fn authenticate_by<C, I, E>(
        self,
        conditions: C,
        passwords: Passwords<M>,
        db: &E,
    ) -> Result<Option<M>>
    where
        C: IntoCond<S, I>,
        E: Executor,
    {
        if passwords
            .checks
            .iter()
            .any(|(_, _, secret)| secret.is_none())
        {
            return Ok(None);
        }
        let found = self.find_by(conditions, db).await?;
        let Some(record) = found else {
            for (_, cost, secret) in &passwords.checks {
                if let Some(secret) = secret {
                    let _ = digest(secret, *cost);
                }
            }
            return Ok(None);
        };
        let binds = record.__binds();
        let all = passwords
            .checks
            .iter()
            .all(|(at, _, secret)| match (binds.get(*at), secret) {
                (Some(Bind::Text(stored)), Some(secret)) => verify(stored, secret),
                _ => false,
            });
        Ok(all.then_some(record))
    }
}
