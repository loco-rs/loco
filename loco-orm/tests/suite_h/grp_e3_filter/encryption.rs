//! Encrypted attributes (D908): `Encrypted<S>` columns, deterministic and not, keys from config,
//! key rotation, unencrypted-data support, and equality queries on deterministic columns.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

fn config(primary: &str, plain_ok: bool) -> EncryptionConfig {
    serde_json::from_value(serde_json::json!({
        "primary_key": primary,
        "deterministic_key": "det-secret",
        "key_derivation_salt": "salt",
        "support_unencrypted_data": plain_ok,
    }))
    .unwrap()
}

static KEYS: OnceLock<Encryptor> = OnceLock::new();
fn keys() -> &'static Encryptor {
    KEYS.get_or_init(|| Encryptor::new(&config("primary-secret", false)).unwrap())
}

pub struct Random;
impl Scheme for Random {
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
pub struct Determ;
impl Scheme for Determ {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table_name = "enc_people")]
pub struct Person {
    pub id: Id<Person>,
    pub email: Option<Encrypted<Determ>>,
    pub note: Option<Encrypted<Random>>,
}

/// The same table read without decryption: what is on disk.
#[model(table_name = "enc_people")]
pub struct OnDisk {
    pub id: Id<OnDisk>,
    pub email: Option<String>,
    pub note: Option<String>,
}

#[test]
fn round_trip_both_modes() {
    let e = keys();
    for det in [false, true] {
        let c = e.encrypt("héllo wörld", det).unwrap();
        assert!(!c.contains("llo"));
        assert_eq!(e.decrypt(&c, det).unwrap(), "héllo wörld");
    }
}

#[test]
fn deterministic_is_stable_and_random_is_not() {
    let e = keys();
    assert_eq!(
        e.encrypt("a@b.c", true).unwrap(),
        e.encrypt("a@b.c", true).unwrap()
    );
    assert_ne!(
        e.encrypt("a@b.c", false).unwrap(),
        e.encrypt("a@b.c", false).unwrap()
    );
    assert_ne!(
        e.encrypt("a@b.c", true).unwrap(),
        e.encrypt("a@b.d", true).unwrap()
    );
}

#[test]
fn tampering_and_wrong_keys_fail() {
    let e = keys();
    let c = e.encrypt("secret", false).unwrap();
    let other = Encryptor::new(&config("other-secret", false)).unwrap();
    assert!(other.decrypt(&c, false).is_err());
    assert!(e
        .decrypt(&c.replace("\"p\":\"", "\"p\":\"AA"), false)
        .is_err());
    assert!(e.decrypt("not a message", false).is_err());
}

#[test]
fn retired_keys_still_decrypt_and_unencrypted_data_is_optional() {
    let old = Encryptor::new(&config("old-secret", false)).unwrap();
    let c = old.encrypt("secret", false).unwrap();
    let rotated: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": ["new-secret", "old-secret"],
        "deterministic_key": "det-secret",
        "key_derivation_salt": "salt",
        "support_unencrypted_data": true,
    }))
    .unwrap();
    let new = Encryptor::new(&rotated).unwrap();
    assert_eq!(new.decrypt(&c, false).unwrap(), "secret");
    assert_ne!(new.encrypt("secret", false).unwrap(), c);
    assert_eq!(new.decrypt("plain", false).unwrap(), "plain");
}

#[test]
fn an_empty_key_is_rejected() {
    assert!(Encryptor::new(&config("", false)).is_err());
}

#[tokio::test]
async fn stored_encrypted_read_back_and_queried() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    raw::execute(
        "CREATE TABLE enc_people (id INTEGER PRIMARY KEY AUTOINCREMENT, email TEXT, note TEXT)",
    )
    .run()
    .on(&db)
    .await?;
    let ann = Person::new()
        .set(Person::email, Some(Encrypted::new("ann@example.com")))
        .set(Person::note, Some(Encrypted::new("likes tea")))
        .create()
        .on(&db)
        .await?;
    Person::new()
        .set(Person::email, None)
        .set(Person::note, None)
        .create()
        .on(&db)
        .await?;

    // The column holds ciphertext, not the plaintext.
    let stored = OnDisk::all().on(&db).await?;
    assert!(!stored[0].email.clone().unwrap().contains("ann@example.com"));

    // Read back as plaintext; NULL stays NULL.
    let found = Person::find(ann.id).on(&db).await?;
    assert_eq!(found.email.unwrap().0, "ann@example.com");
    assert_eq!(found.note.unwrap().0, "likes tea");
    assert!(Person::find(Id::new(2)).on(&db).await?.email.is_none());

    // A deterministic column answers equality; a random one does not.
    let hit = Person::filter(Person::email.eq(Encrypted::<Determ>::new("ann@example.com")))
        .all()
        .on(&db)
        .await?;
    assert_eq!(hit.len(), 1);
    let miss = Person::filter(Person::note.eq(Encrypted::<Random>::new("likes tea")))
        .all()
        .on(&db)
        .await?;
    assert!(miss.is_empty());
    Ok(())
}

#[test]
fn debug_hides_the_plaintext() {
    assert_eq!(
        format!("{:?}", Encrypted::<Random>::new("x")),
        "Encrypted([FILTERED])"
    );
}
