//! The keys of the app's `#[encrypts]` columns.
//!
//! They are the credentials Rails calls `active_record_encryption`:
//!
//! ```yaml
//! # cargo loco credentials edit --environment production
//! active_record_encryption:
//!   primary_key: ..
//!   deterministic_key: ..
//!   key_derivation_salt: ..
//! ```
//!
//! Without them the keys are made from `LOCO_MASTER_KEY`. Setting the three
//! later changes the keys, so columns written before are no longer readable.
//! With neither, the app boots, and reading or writing an encrypted column is
//! a configuration error.

use loco_orm::{encryption::OneOrMany, EncryptionConfig, Encryptor};

use crate::{
    credentials::{Credentials, MASTER_KEY_VAR},
    env_vars, Error, Result,
};

/// Where the encryption keys come from.
pub trait KeySource {
    /// The keys; `None` when this source has none.
    ///
    /// # Errors
    ///
    /// When the source cannot be read.
    fn keys(&self) -> Result<Option<EncryptionConfig>>;
}

/// The keys under `active_record_encryption` in the credentials.
impl KeySource for Credentials {
    fn keys(&self) -> Result<Option<EncryptionConfig>> {
        const NAMES: [&str; 3] = ["primary_key", "deterministic_key", "key_derivation_salt"];
        let values = NAMES.map(|name| {
            self.get(&format!("active_record_encryption.{name}"))
                .filter(|value| !value.trim().is_empty())
        });
        match values {
            [None, None, None] => Ok(None),
            [Some(primary), Some(deterministic), Some(salt)] => {
                Ok(Some(config(primary, deterministic, salt)))
            }
            _ => Err(Error::Message(format!(
                "the credentials need all of active_record_encryption.{{{}}}",
                NAMES.join(", ")
            ))),
        }
    }
}

fn config(primary: String, deterministic: String, salt: String) -> EncryptionConfig {
    EncryptionConfig {
        primary_key: OneOrMany::One(primary),
        deterministic_key: OneOrMany::One(deterministic),
        key_derivation_salt: salt,
        support_unencrypted_data: false,
        compress: true,
        hash_digest_class: loco_orm::crypto::Digest::Sha256,
    }
}

/// Keys made from the one secret in `LOCO_MASTER_KEY`.
#[derive(Debug, Clone, Copy, Default)]
pub struct MasterKey;

/// Shorter than this is a typo or a placeholder, not a key.
const MIN_LENGTH: usize = 32;

impl KeySource for MasterKey {
    fn keys(&self) -> Result<Option<EncryptionConfig>> {
        env_vars::var(MASTER_KEY_VAR)
            .filter(|key| !key.is_empty())
            .map(|key| from_master_key(&key))
            .transpose()
    }
}

/// The two keys differ, so a deterministic column says nothing about the
/// others. The salt is not a secret; it only has to stay the same.
fn from_master_key(key: &str) -> Result<EncryptionConfig> {
    if key.len() < MIN_LENGTH {
        return Err(Error::Message(format!(
            "{} is shorter than {MIN_LENGTH} characters; make one with `openssl rand -hex 32`",
            MASTER_KEY_VAR
        )));
    }
    Ok(config(
        format!("primary_key:{key}"),
        format!("deterministic_key:{key}"),
        "loco.active_record_encryption".to_string(),
    ))
}

/// Makes the keys of the first of `sources` that has any the ones `#[encrypts]`
/// columns use. Returns whether there are keys now. They are set once per process.
///
/// # Errors
///
/// When the source cannot be read or a key is not usable.
pub fn install(sources: &[&dyn KeySource]) -> Result<bool> {
    if Encryptor::installed().is_some() {
        return Ok(true);
    }
    let Some(config) = first(sources)? else {
        return Ok(false);
    };
    let encryptor = Encryptor::new(&config)
        .map_err(|err| Error::Message(format!("the encryption keys are not usable: {err}")))?;
    encryptor.install();
    Ok(true)
}

fn first(sources: &[&dyn KeySource]) -> Result<Option<EncryptionConfig>> {
    for source in sources {
        if let Some(keys) = source.keys()? {
            return Ok(Some(keys));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_master_key_makes_a_working_key_set() {
        let key = "0123456789abcdef0123456789abcdef";
        let encryptor = Encryptor::new(&from_master_key(key).unwrap()).unwrap();
        let once = encryptor.encrypt("secret", true).unwrap();
        assert_eq!(once, encryptor.encrypt("secret", true).unwrap());
        assert_ne!(once, encryptor.encrypt("secret", false).unwrap());
        assert_eq!(encryptor.decrypt(&once, true).unwrap(), "secret");
        assert!(encryptor.decrypt(&once, false).is_err());

        let other = from_master_key("another key of thirty-two characters").unwrap();
        assert!(Encryptor::new(&other)
            .unwrap()
            .decrypt(&once, true)
            .is_err());
    }

    #[test]
    fn a_short_master_key_is_refused() {
        let err = from_master_key("changeme").unwrap_err().to_string();
        assert!(err.contains("LOCO_MASTER_KEY"), "{err}");
        assert!(!err.contains("changeme"), "{err}");
    }

    #[test]
    fn the_credentials_come_before_the_master_key() {
        struct Fallback;
        impl KeySource for Fallback {
            fn keys(&self) -> Result<Option<EncryptionConfig>> {
                from_master_key("0123456789abcdef0123456789abcdef").map(Some)
            }
        }
        let salt = |yaml: &str| {
            let credentials = Credentials::from_yaml(yaml).unwrap();
            first(&[&credentials, &Fallback]).map(|keys| keys.unwrap().key_derivation_salt)
        };
        let set = "active_record_encryption: {primary_key: a, deterministic_key: b, \
                   key_derivation_salt: c}";
        assert_eq!(salt(set).unwrap(), "c");
        assert_eq!(
            salt("smtp: {password: x}").unwrap(),
            "loco.active_record_encryption"
        );
        // One left out is a mistake, not a reason to use other keys.
        let err = salt("active_record_encryption: {primary_key: hunter2}").unwrap_err();
        assert!(err.to_string().contains("deterministic_key"), "{err}");
        assert!(!err.to_string().contains("hunter2"), "{err}");
    }
}
