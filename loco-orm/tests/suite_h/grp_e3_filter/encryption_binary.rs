//! Encrypted binary columns: `EncryptedBytes` and `EncryptedJson` on `bytea`/`blob`.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{EncryptedBytes, EncryptedJson, EncryptionConfig, Encryptor, Scheme};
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

pub struct Rand;
impl Scheme for Rand {
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table_name = "bin_books")]
pub struct Book {
    pub id: Id<Book>,
    pub logo: Option<EncryptedBytes<Rand>>,
}

#[model(table_name = "bin_books")]
pub struct RawBook {
    pub id: Id<RawBook>,
    pub logo: Option<Vec<u8>>,
}

#[model(table_name = "bin_lights")]
pub struct Light {
    pub id: Id<Light>,
    pub logo: Option<EncryptedJson<Vec<String>, Rand>>,
}

#[model(table_name = "bin_lights")]
pub struct RawLight {
    pub id: Id<RawLight>,
    pub logo: Option<Vec<u8>>,
}

fn bytes(range: std::ops::RangeInclusive<u8>) -> Vec<u8> {
    range.collect()
}

async fn binary_round_trip(db: &Db) {
    // `test_binary_data_can_be_encrypted`: all 256 byte values (compressed), NULL and "".
    let all = bytes(0..=255);
    let book = Book::new()
        .set(Book::logo, Some(EncryptedBytes::new(all.clone())))
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(book.logo.unwrap().0, all);
    let nil = Book::new()
        .set(Book::logo, None)
        .create()
        .on(db)
        .await
        .unwrap();
    assert!(nil.logo.is_none());
    let empty = Book::new()
        .set(Book::logo, Some(EncryptedBytes::new(Vec::new())))
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(empty.logo.unwrap().0, Vec::<u8>::new());

    // `..uncompressed`: 128 bytes stay under the 140 threshold; the stored value is a message.
    for part in [bytes(0..=127), bytes(128..=255)] {
        let rec = Book::new()
            .set(Book::logo, Some(EncryptedBytes::new(part.clone())))
            .create()
            .on(db)
            .await
            .unwrap();
        let id = *rec.id.get();
        let stored = RawBook::find(Id::new(id))
            .on(db)
            .await
            .unwrap()
            .logo
            .unwrap();
        assert_ne!(stored, part);
        assert!(keys().encrypted(std::str::from_utf8(&stored).unwrap()));
        assert_eq!(
            Book::find(Id::new(id))
                .on(db)
                .await
                .unwrap()
                .logo
                .unwrap()
                .0,
            part
        );
    }
}

/// The guide's "What the encryption does not protect": without its `compressed` header, which
/// is not authenticated (as in Rails), a bytes column gives the compressed bytes.
async fn compressed_header_is_not_authenticated(db: &Db) {
    let all = bytes(0..=255);
    let book = Book::new()
        .set(Book::logo, Some(EncryptedBytes::new(all.clone())))
        .create()
        .on(db)
        .await
        .unwrap();
    let raw = RawBook::find(Id::new(*book.id.get())).on(db).await.unwrap();
    let mut message: serde_json::Value =
        serde_json::from_slice(raw.logo.as_ref().unwrap()).unwrap();
    assert!(message["h"].as_object_mut().unwrap().remove("c").is_some());
    raw.change()
        .set(RawBook::logo, Some(serde_json::to_vec(&message).unwrap()))
        .update()
        .on(db)
        .await
        .unwrap();
    let read = Book::find(book.id).on(db).await.unwrap().logo.unwrap().0;
    assert_ne!(read, all);
    assert_eq!(read[0], 0x78, "a zlib stream");
}

async fn serialized_round_trip(db: &Db) {
    // `test_serialized_binary_data_can_be_encrypted`: a JSON-serialized value in a binary column.
    let json: Vec<String> = (32u8..=127).map(|b| char::from(b).to_string()).collect();
    let rec = Light::new()
        .set(Light::logo, Some(EncryptedJson::new(json.clone())))
        .create()
        .on(db)
        .await
        .unwrap();
    let id = *rec.id.get();
    let stored = RawLight::find(Id::new(id))
        .on(db)
        .await
        .unwrap()
        .logo
        .unwrap();
    assert!(keys().encrypted(std::str::from_utf8(&stored).unwrap()));
    assert_eq!(
        Light::find(Id::new(id))
            .on(db)
            .await
            .unwrap()
            .logo
            .unwrap()
            .0,
        json
    );
}

#[tokio::test]
async fn binary_data_can_be_encrypted() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE bin_books (id INTEGER PRIMARY KEY, logo BLOB)")
        .run()
        .on(&db)
        .await
        .unwrap();
    binary_round_trip(&db).await;
    compressed_header_is_not_authenticated(&db).await;
}

#[tokio::test]
async fn serialized_binary_data_can_be_encrypted() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE bin_lights (id INTEGER PRIMARY KEY, logo BLOB)")
        .run()
        .on(&db)
        .await
        .unwrap();
    serialized_round_trip(&db).await;
}

#[tokio::test]
async fn binary_data_can_be_encrypted_postgres() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS bin_books",
        "DROP TABLE IF EXISTS bin_lights",
        "CREATE TABLE bin_books (id BIGSERIAL PRIMARY KEY, logo BYTEA)",
        "CREATE TABLE bin_lights (id BIGSERIAL PRIMARY KEY, logo BYTEA)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    binary_round_trip(&db).await;
    compressed_header_is_not_authenticated(&db).await;
    serialized_round_trip(&db).await;
    for sql in ["DROP TABLE bin_books", "DROP TABLE bin_lights"] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
}
