#[cfg(feature = "auth")]
pub mod basic;
#[cfg(feature = "auth")]
pub mod jwt;

#[cfg(feature = "auth_session")]
pub mod cookies;
#[cfg(feature = "auth_session")]
pub mod session;
#[cfg(feature = "auth_session")]
pub mod session_store;

#[cfg(feature = "auth_oauth")]
pub mod oauth;

/// Equality that does not stop at the first differing byte.
///
/// Inputs of different lengths return early, so the length is not secret.
/// Compare fixed-size digests when the length must not leak.
#[cfg(feature = "auth")]
pub(crate) fn ct_eq(a: impl AsRef<[u8]>, b: impl AsRef<[u8]>) -> bool {
    let (a, b) = (a.as_ref(), b.as_ref());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}
