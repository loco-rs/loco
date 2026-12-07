//! Secure tokens (Rails `has_secure_token`, D219): `#[column(secure_token)]` fills a `String`
//! column on create with a random base58 string, and `record.regenerate(Model::token, db)`
//! replaces it.

/// The 58 characters of Rails' `SecureRandom.base58`: no `0`, `O`, `I` or `l`.
const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// A random base58 token of `N` characters (24 unless the column says `secure_token(length = n)`).
///
/// `N` below 24 does not compile (Rails raises `MinimumLengthError`).
#[must_use]
pub fn secure_token<const N: usize>() -> String {
    const { assert!(N >= 24, "a secure token is at least 24 characters") };
    random(N)
}

pub(crate) fn random(length: usize) -> String {
    let mut out = String::with_capacity(length);
    while out.len() < length {
        let id = uuid::Uuid::new_v4();
        let bytes = id.as_bytes();
        // Bytes 6 and 8 carry the version and variant bits: not random, so skipped.
        for (at, byte) in bytes.iter().enumerate() {
            // 232 = 4 * 58: a byte at or above it would favour the first characters.
            if at != 6 && at != 8 && *byte < 232 && out.len() < length {
                out.push(char::from(ALPHABET[usize::from(*byte) % 58]));
            }
        }
    }
    out
}

/// A `String` column declared `#[column(secure_token)]`: the token length, and the columns
/// [`Record::regenerate`](crate::Record::regenerate) accepts.
pub trait SecureToken: crate::Column {
    /// The token's length in characters.
    const LENGTH: usize;
}
