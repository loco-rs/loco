#[cfg(feature = "auth")]
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(feature = "auth")]
use crate::{environment::Environment, Error, Result};
#[cfg(feature = "auth")]
use argon2::{
    password_hash::{rand_core::OsRng, SaltString},
    Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier, Version,
};
use rand::{distr::Alphanumeric, rng, Rng};

/// Whether [`hash_password`] uses the minimum Argon2 cost.
#[cfg(feature = "auth")]
static MINIMUM_COST: AtomicBool = AtomicBool::new(false);

/// Sets the cost of [`hash_password`] for the environment the app boots in:
/// the minimum in [`Environment::Test`], the Argon2 default in every other.
#[cfg(feature = "auth")]
pub(crate) fn configure(environment: &Environment) {
    MINIMUM_COST.store(uses_minimum_cost(environment), Ordering::Relaxed);
}

#[cfg(feature = "auth")]
fn uses_minimum_cost(environment: &Environment) -> bool {
    *environment == Environment::Test
}

#[cfg(feature = "auth")]
fn params(minimum_cost: bool) -> Result<Params> {
    if minimum_cost {
        Params::new(
            Params::MIN_M_COST,
            Params::MIN_T_COST,
            Params::MIN_P_COST,
            None,
        )
        .map_err(Error::msg)
    } else {
        Ok(Params::default())
    }
}

#[cfg(feature = "auth")]
/// Hashes a plain text password and returns the hashed result.
///
/// An app booted in the test environment hashes with the minimum Argon2 cost,
/// so that a test suite does not pay the production cost for every user it
/// creates. [`verify_password`] accepts hashes of either cost.
///
/// # Errors
///
/// Return [`argon2::password_hash::Result`] when could not hash the given
/// password.
///
/// # Example
/// ```rust
/// use loco_rs::hash;
///
/// hash::hash_password("password-to-hash");
/// ```
pub fn hash_password(pass: &str) -> Result<String> {
    hash_with(pass, params(MINIMUM_COST.load(Ordering::Relaxed))?)
}

#[cfg(feature = "auth")]
fn hash_with(pass: &str, params: Params) -> Result<String> {
    let arg2 = Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let salt = SaltString::generate(&mut OsRng);

    Ok(arg2
        .hash_password(pass.as_bytes(), &salt)
        .map_err(Error::msg)?
        .to_string())
}

/// Verifies a plain text password against a hashed password.
///
/// # Errors
///
/// Return [`argon2::password_hash::Result`] when could verify the given data.
///
/// # Example
/// ```rust
/// use loco_rs::hash;
///
/// hash::verify_password("password", "hashed-password");
/// ```
#[cfg(feature = "auth")]
#[must_use]
pub fn verify_password(pass: &str, hashed_password: &str) -> bool {
    let arg2 = Argon2::new(
        argon2::Algorithm::Argon2id,
        Version::V0x13,
        Params::default(),
    );
    let Ok(hash) = PasswordHash::new(hashed_password) else {
        return false;
    };
    arg2.verify_password(pass.as_bytes(), &hash).is_ok()
}

/// Generates a random alphanumeric string of the specified length.
///
/// # Example
///
/// ```rust
/// use loco_rs::hash;
///
/// let rand_str = hash::random_string(10);
/// assert_eq!(rand_str.len(), 10);
/// assert_ne!(rand_str, hash::random_string(10));
///
/// ```
pub fn random_string(length: usize) -> String {
    rng()
        .sample_iter(&Alphanumeric)
        .take(length)
        .map(char::from)
        .collect()
}

#[cfg(test)]
mod tests {

    use super::*;

    #[cfg(feature = "auth")]
    #[test]
    fn can_hah_password() {
        let pass = "password-1234";

        let hash_pass = hash_password(pass).unwrap();

        assert!(verify_password(pass, &hash_pass));
    }

    #[cfg(feature = "auth")]
    #[test]
    fn only_the_test_environment_uses_minimum_cost() {
        assert!(uses_minimum_cost(&Environment::Test));
        assert!(!uses_minimum_cost(&Environment::Development));
        assert!(!uses_minimum_cost(&Environment::Production));
        assert!(!uses_minimum_cost(&Environment::Any("staging".to_string())));
    }

    #[cfg(feature = "auth")]
    #[test]
    fn hashes_of_either_cost_verify() {
        let pass = "password-1234";

        let minimum = hash_with(pass, params(true).unwrap()).unwrap();
        assert!(minimum.starts_with("$argon2id$v=19$m=8,t=1,p=1$"));
        assert!(verify_password(pass, &minimum));
        assert!(!verify_password("another-password", &minimum));

        let default = hash_with(pass, params(false).unwrap()).unwrap();
        assert!(default.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
        assert!(verify_password(pass, &default));
        assert!(!verify_password("another-password", &default));
    }

    #[test]
    fn can_random_string() {
        let random_length = 32;
        let first = random_string(random_length);
        assert_eq!(first.len(), random_length);
        let second: String = random_string(random_length);
        assert_eq!(second.len(), random_length);
        assert_ne!(first, second);
    }
}
