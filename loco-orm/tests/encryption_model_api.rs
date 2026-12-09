//! Model-level encryption API (D1034): listing encrypted attributes.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

static KEYS: OnceLock<Encryptor> = OnceLock::new();
fn keys() -> &'static Encryptor {
    KEYS.get_or_init(|| {
        let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s",
        }))
        .unwrap();
        Encryptor::new(&cfg).unwrap()
    })
}

pub struct Det;
impl Scheme for Det {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
pub struct Rand;
impl Scheme for Rand {
    const DETERMINISTIC: bool = false;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table = "api_people")]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
    pub email: Option<Encrypted<Det>>,
    pub note: Option<Encrypted<Rand>>,
}

#[test]
fn lists_encrypted_and_deterministic_attributes() {
    assert_eq!(Person::encrypted_attributes(), vec!["email", "note"]);
    assert_eq!(Person::deterministic_encrypted_attributes(), vec!["email"]);
    let name = Person::COLUMNS.iter().find(|c| c.name == "name").unwrap();
    assert!(name.encryption.is_none());
}
