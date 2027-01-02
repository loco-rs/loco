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
//! `primary_key` may be a list, oldest first: the last one encrypts and every
//! one decrypts. To rotate, append the new key, re-encrypt the rows, then
//! remove the old one. `deterministic_key` cannot be rotated: more than one
//! is an error when the app boots.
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
        const BLOCK: &str = "active_record_encryption";
        const NAMES: [&str; 3] = ["primary_key", "deterministic_key", "key_derivation_salt"];
        if let Some(key) = self.misspelled(BLOCK) {
            return Err(Error::Message(format!(
                "the credentials have an unknown key `{key}`: did you mean `{BLOCK}`?"
            )));
        }
        // `primary_key` alone may be the app's own, unless its block is named nearly like this
        // one. The other two are of no other block.
        if let Some(key) = self.elsewhere(BLOCK, &NAMES[1..]) {
            return Err(Error::Message(format!(
                "the credentials hold keys for encrypted columns at `{key}`, where nothing reads \
                 them: put {} under `{BLOCK}`",
                NAMES.join(", ")
            )));
        }
        if self.node(BLOCK).is_some_and(|block| !block.is_mapping()) {
            return Err(Error::Message(format!(
                "`{BLOCK}` in the credentials must hold the keys {}, not a single value or a list",
                NAMES.join(", ")
            )));
        }
        if let Some(key) = self.unknown_key(BLOCK, &NAMES) {
            return Err(Error::Message(format!(
                "the credentials have an unknown key `{BLOCK}.{key}`: valid keys are {}",
                NAMES.join(", ")
            )));
        }
        let list = |name: &str| self.get_list(&format!("active_record_encryption.{name}"));
        let primary = list(NAMES[0])?;
        let deterministic = list(NAMES[1])?;
        let mut salt = list(NAMES[2])?;
        match (primary.is_empty(), deterministic.is_empty(), salt.len()) {
            (true, true, 0) => Ok(None),
            (false, false, 1) => Ok(Some(config(
                OneOrMany::Many(primary),
                OneOrMany::Many(deterministic),
                salt.remove(0),
            ))),
            (_, _, 2..) => Err(Error::string(
                "active_record_encryption.key_derivation_salt must be one value: every key is \
                 derived with the same salt",
            )),
            _ => Err(Error::Message(format!(
                "the credentials need all of active_record_encryption.{{{}}}",
                NAMES.join(", ")
            ))),
        }
    }
}

fn config(primary: OneOrMany, deterministic: OneOrMany, salt: String) -> EncryptionConfig {
    EncryptionConfig {
        primary_key: primary,
        deterministic_key: deterministic,
        key_derivation_salt: salt,
        support_unencrypted_data: false,
        extend_queries: false,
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
            "{MASTER_KEY_VAR} is shorter than {MIN_LENGTH} characters; make one with `openssl rand -hex 32`",
        )));
    }
    Ok(config(
        OneOrMany::One(format!("primary_key:{key}")),
        OneOrMany::One(format!("deterministic_key:{key}")),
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
        // Neither is a block of the wrong kind.
        for wrong in ["5", "hunter2", "[hunter2]", ""] {
            let err = salt(&format!("active_record_encryption: {wrong}")).unwrap_err();
            assert!(err.to_string().contains("must hold the keys"), "{err}");
            assert!(!err.to_string().contains("hunter2"), "{err}");
        }
    }

    fn from_yaml(yaml: &str) -> Result<Encryptor> {
        let config = Credentials::from_yaml(yaml)?.keys()?.expect("keys");
        Encryptor::new(&config).map_err(|err| Error::string(&err.to_string()))
    }

    #[test]
    fn the_last_primary_key_encrypts_and_every_one_decrypts() {
        let keys = |primary: &str| {
            from_yaml(&format!(
                "active_record_encryption:\n  primary_key: {primary}\n  \
                 deterministic_key: det\n  key_derivation_salt: salt\n"
            ))
            .unwrap()
        };
        let (old, new) = (keys("old"), keys("new"));
        let both = keys("[old, new]");

        let before = old.encrypt("secret", false).unwrap();
        assert_eq!(both.decrypt(&before, false).unwrap(), "secret");

        let after = both.encrypt("secret", false).unwrap();
        assert_eq!(new.decrypt(&after, false).unwrap(), "secret");
        assert!(old.decrypt(&after, false).is_err());

        // A list of one is that key.
        assert_eq!(keys("[old]").decrypt(&before, false).unwrap(), "secret");
    }

    #[test]
    fn a_key_list_that_cannot_work_is_refused() {
        let err = |yaml: &str| {
            let err = from_yaml(yaml).err().expect("refused").to_string();
            assert!(!err.contains("hunter"), "{err}");
            err
        };
        let found = err(
            "active_record_encryption: {primary_key: a, deterministic_key: \
                         [hunter1, hunter2], key_derivation_salt: c}",
        );
        assert!(
            found.contains("Deterministic encryption keys can't be rotated"),
            "{found}"
        );
        let found = err(
            "active_record_encryption: {primary_key: a, deterministic_key: b, \
                         key_derivation_salt: [hunter1, hunter2]}",
        );
        assert!(found.contains("key_derivation_salt"), "{found}");
        let found = err("active_record_encryption: {primary_key: [hunter1, ''], \
                         deterministic_key: b, key_derivation_salt: c}");
        assert!(found.contains("primary_key"), "{found}");
        let found = err("active_record_encryption: {primary_key: {a: hunter1}, \
                         deterministic_key: b, key_derivation_salt: c}");
        assert!(found.contains("primary_key"), "{found}");
        let found = err(
            "active_record_encryption: {primary_key: [], deterministic_key: b, \
                         key_derivation_salt: c}",
        );
        assert!(found.contains("need all of"), "{found}");
    }

    #[test]
    fn a_key_that_nothing_reads_is_refused() {
        let err = |yaml: &str| {
            let credentials = Credentials::from_yaml(yaml).unwrap();
            let err = credentials.keys().map(|_| ()).expect_err("refused");
            assert!(!err.to_string().contains("hunter"), "{err}");
            err.to_string()
        };
        let found = err(
            "active_record_encryption: {primary_key: a, deterministic_key: b, \
             key_derivation_salt: c, primary_keys: hunter1}",
        );
        assert!(
            found.contains("active_record_encryption.primary_keys"),
            "{found}"
        );
        let found = err("active_record_encryption: {primry_key: hunter1}");
        assert!(
            found.contains("active_record_encryption.primry_key"),
            "{found}"
        );
        let found = err("active_record_encrypton: {primary_key: hunter1}");
        assert!(found.contains("`active_record_encrypton`"), "{found}");
        assert!(found.contains("`active_record_encryption`"), "{found}");
        for misplaced in [
            "active_record_encrypt: {primary_key: hunter1, key_derivation_salt: hunter2}",
            "encryption: {deterministic_key: hunter1}",
            "record_encryption: {primary_key: hunter1}",
            "deterministic_key: hunter1",
        ] {
            let found = err(misplaced);
            let name = misplaced.split(':').next().unwrap();
            assert!(found.contains(&format!("at `{name}`")), "{found}");
            assert!(found.contains("`active_record_encryption`"), "{found}");
            assert!(!found.contains("hunter"), "{found}");
        }
        // Other names are the app's own.
        let own =
            Credentials::from_yaml("active_record: {primary_key: x}\nencryption: {a: b}").unwrap();
        assert!(own.keys().unwrap().is_none());
    }

    /// The how-to's way from `LOCO_MASTER_KEY` to keys of their own.
    #[test]
    fn the_master_keys_can_be_written_out_as_credentials() {
        let master = "0123456789abcdef0123456789abcdef";
        let derived = Encryptor::new(&from_master_key(master).unwrap()).unwrap();
        let written = from_yaml(&format!(
            "active_record_encryption:\n  primary_key: ['primary_key:{master}', new]\n  \
             deterministic_key: 'deterministic_key:{master}'\n  \
             key_derivation_salt: loco.active_record_encryption\n"
        ))
        .unwrap();
        for deterministic in [false, true] {
            let stored = derived.encrypt("secret", deterministic).unwrap();
            assert_eq!(written.decrypt(&stored, deterministic).unwrap(), "secret");
        }
    }
}
