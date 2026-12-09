//! Model-level encryption API (D1034): listing encrypted attributes.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

static KEYS: OnceLock<Encryptor> = OnceLock::new();
fn keys() -> &'static Encryptor {
    KEYS.get_or_init(|| {
        let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s", "support_unencrypted_data": true,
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

#[model(table = "api_secret")]
pub struct Plain {
    pub id: Id<Plain>,
    pub email: Option<String>,
}

#[model(table = "api_secret")]
pub struct Secret {
    pub id: Id<Secret>,
    pub email: Option<Encrypted<Det>>,
    pub note: Option<Encrypted<Rand>>,
}

#[tokio::test]
async fn encrypt_and_decrypt_rewrite_the_row() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE api_secret (id INTEGER PRIMARY KEY, email TEXT, note TEXT)")
        .run(&db)
        .await
        .unwrap();
    rewrite_round_trip(&db).await;
}

#[tokio::test]
async fn encrypt_and_decrypt_rewrite_the_row_postgres() {
    let Ok(url) = std::env::var("ORM_PG_URL") else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS api_secret")
        .run(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE api_secret (id BIGSERIAL PRIMARY KEY, email TEXT, note TEXT)")
        .run(&db)
        .await
        .unwrap();
    rewrite_round_trip(&db).await;
    raw::execute("DROP TABLE api_secret")
        .run(&db)
        .await
        .unwrap();
}

async fn rewrite_round_trip(db: &Db) {
    let db = db.clone();
    let rec = Secret::new()
        .email(Some(Encrypted::new("a@b.io")))
        .note(None)
        .create(&db)
        .await
        .unwrap();
    let ct = rec.ciphertext_for("email").unwrap();
    assert!(Encrypted::<Det>::is_encrypted(&ct));
    assert_eq!(rec.ciphertext_for("note"), None);
    assert_eq!(rec.ciphertext_for("id"), None);

    let id = *rec.id.get();
    let plain_of =
        |db: Db| async move { Plain::find(Id::new(id), &db).await.unwrap().email.unwrap() };
    let clear = rec.decrypt(&db).await.unwrap();
    assert_eq!(clear.email.as_ref().unwrap().0, "a@b.io");
    assert_eq!(plain_of(db.clone()).await, "a@b.io");
    let sealed = clear.encrypt(&db).await.unwrap();
    assert_eq!(sealed.email.as_ref().unwrap().0, "a@b.io");
    assert!(Encrypted::<Det>::is_encrypted(&plain_of(db.clone()).await));
    // Twice over is the same as once (Rails: encrypt/decrypt can be invoked multiple times).
    let again = sealed
        .decrypt(&db)
        .await
        .unwrap()
        .decrypt(&db)
        .await
        .unwrap();
    assert_eq!(plain_of(db.clone()).await, "a@b.io");
    assert_eq!(again.email.unwrap().0, "a@b.io");
}
