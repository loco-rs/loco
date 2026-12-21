//! The keys of the app's `#[encrypts]` columns.
//!
//! [`KeySource`] says where they come from. Boot reads [`MasterKey`]: one
//! secret, `LOCO_MASTER_KEY`, that the three values of Rails'
//! `active_record_encryption` are made from. Without it the app boots, and
//! reading or writing an encrypted column is a configuration error.

use loco_orm::{encryption::OneOrMany, EncryptionConfig, Encryptor};

use crate::{env_vars, Error, Result};

/// Where the encryption keys come from.
pub trait KeySource {
    /// The keys; `None` when this source has none.
    ///
    /// # Errors
    ///
    /// When the source cannot be read.
    fn keys(&self) -> Result<Option<EncryptionConfig>>;
}

/// Keys made from the one secret in `LOCO_MASTER_KEY`.
#[derive(Debug, Clone, Copy, Default)]
pub struct MasterKey;

/// Shorter than this is a typo or a placeholder, not a key.
const MIN_LENGTH: usize = 32;

impl KeySource for MasterKey {
    fn keys(&self) -> Result<Option<EncryptionConfig>> {
        env_vars::var(env_vars::LOCO_MASTER_KEY)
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
            env_vars::LOCO_MASTER_KEY
        )));
    }
    Ok(EncryptionConfig {
        primary_key: OneOrMany::One(format!("primary_key:{key}")),
        deterministic_key: OneOrMany::One(format!("deterministic_key:{key}")),
        key_derivation_salt: "loco.active_record_encryption".to_string(),
        support_unencrypted_data: false,
        compress: true,
        hash_digest_class: loco_orm::crypto::Digest::Sha256,
    })
}

/// Makes the keys of `source` the ones `#[encrypts]` columns use. Returns
/// whether there are keys now. They are set once per process.
///
/// # Errors
///
/// When the source cannot be read or a key is not usable.
pub fn install(source: &dyn KeySource) -> Result<bool> {
    if Encryptor::installed().is_some() {
        return Ok(true);
    }
    let Some(config) = source.keys()? else {
        return Ok(false);
    };
    let encryptor = Encryptor::new(&config)
        .map_err(|err| Error::Message(format!("the encryption keys are not usable: {err}")))?;
    encryptor.install();
    Ok(true)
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
}
