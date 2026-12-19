//! `support_unencrypted_data` on and off (D973; Rails `unencrypted_attributes_test`).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

fn enc(plain_ok: bool) -> Encryptor {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": "p", "deterministic_key": "d",
        "key_derivation_salt": "salt", "support_unencrypted_data": plain_ok,
    }))
    .unwrap();
    Encryptor::new(&cfg).unwrap()
}

static STRICT: OnceLock<Encryptor> = OnceLock::new();
static LENIENT: OnceLock<Encryptor> = OnceLock::new();

pub struct Strict;
impl Scheme for Strict {
    fn encryptor() -> &'static Encryptor {
        STRICT.get_or_init(|| enc(false))
    }
}
pub struct Lenient;
impl Scheme for Lenient {
    fn encryptor() -> &'static Encryptor {
        LENIENT.get_or_init(|| enc(true))
    }
}

#[model(table_name = "d973_strict")]
pub struct StrictRow {
    pub id: Id<StrictRow>,
    pub body: Option<Encrypted<Strict>>,
}
#[model(table_name = "d973_lenient")]
pub struct LenientRow {
    pub id: Id<LenientRow>,
    pub body: Option<Encrypted<Lenient>>,
}

#[model(table_name = "d973_lenient")]
pub struct LenientDisk {
    pub id: Id<LenientDisk>,
    pub body: Option<String>,
}

async fn setup() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for t in ["d973_strict", "d973_lenient"] {
        raw::execute(&format!(
            "CREATE TABLE {t} (id INTEGER PRIMARY KEY, body TEXT)"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
        raw::execute(&format!(
            "INSERT INTO {t} (id, body) VALUES (1, 'written before encryption')"
        ))
        .run()
        .on(&db)
        .await
        .unwrap();
    }
    db
}

/// `support_unencrypted_data` off: an unencrypted value is a decryption error, while a value
/// the scheme wrote itself reads back normally.
#[tokio::test]
async fn off_refuses_unencrypted_data_and_reads_encrypted_data_normally() {
    let db = setup().await;
    assert!(StrictRow::find(Id::new(1)).on(&db).await.is_err());
    let made = StrictRow::new()
        .set(StrictRow::body, Some(Encrypted::new("secret")))
        .create()
        .on(&db)
        .await
        .unwrap();
    let again = StrictRow::find(Id::new(*made.id.get()))
        .on(&db)
        .await
        .unwrap();
    assert_eq!(again.body.unwrap().0, "secret");
}

/// `support_unencrypted_data` on: the unencrypted value reads as is, and the next write
/// encrypts it.
#[tokio::test]
async fn on_reads_unencrypted_data_and_encrypts_on_the_next_write() {
    let db = setup().await;
    let row = LenientRow::find(Id::new(1)).on(&db).await.unwrap();
    assert_eq!(row.body.as_ref().unwrap().0, "written before encryption");
    row.change()
        .set(LenientRow::body, Some(Encrypted::new("now encrypted")))
        .update()
        .on(&db)
        .await
        .unwrap();
    let disk = LenientDisk::find(Id::new(1))
        .on(&db)
        .await
        .unwrap()
        .body
        .unwrap();
    let disk = [disk];
    assert!(Encrypted::<Lenient>::encrypted(&disk[0]));
    assert!(!disk[0].contains("now encrypted"));
    let row = LenientRow::find(Id::new(1)).on(&db).await.unwrap();
    assert_eq!(row.body.unwrap().0, "now encrypted");
}
