//! Rails `forced_encoding_for_deterministic_encryption` (unit XB, D1833), the part that has a
//! Rust form. Ruby strings carry an encoding tag; Rust strings are always UTF-8, so "keeps
//! US-ASCII" and "forces the configured encoding" have nothing to show. What is left is the
//! forced UTF-8 conversion of bytes that are not UTF-8: `encryptable_record_test#test_forced_
//! encoding_for_deterministic_attributes_will_replace_invalid_characters` (`"Hello \x93\xfa"`
//! reads back as `"Hello ��"`), written as `Encrypted::from_utf8_lossy`. SQLite always,
//! PostgreSQL when `ORM_PG_URL` is set.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Dialect, Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

use super::common;

fn encryptor() -> &'static Encryptor {
    static E: OnceLock<Encryptor> = OnceLock::new();
    E.get_or_init(|| {
        let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s",
        }))
        .unwrap();
        Encryptor::new(&config).unwrap()
    })
}

pub struct Det;
impl Scheme for Det {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        encryptor()
    }
}

#[model(table_name = "xb_enc_books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: Option<Encrypted<Det>>,
}

#[test]
fn from_utf8_lossy_replaces_invalid_bytes_and_keeps_valid_text() {
    assert_eq!(
        Encrypted::<Det>::from_utf8_lossy(b"Hello \x93\xfa").0,
        "Hello \u{FFFD}\u{FFFD}"
    );
    assert_eq!(Encrypted::<Det>::from_utf8_lossy(b"Dune").0, "Dune");
    assert_eq!(
        Encrypted::<Det>::from_utf8_lossy("Zażółć".as_bytes()).0,
        "Zażółć"
    );
}

#[tokio::test]
async fn invalid_bytes_are_replaced_before_they_are_encrypted() -> Result<()> {
    for db in common::dbs("xb_enc_lossy").await {
        raw::execute("DROP TABLE IF EXISTS xb_enc_books")
            .run()
            .on(&db)
            .await?;
        let pk = if db.dialect() == Dialect::Sqlite {
            "INTEGER PRIMARY KEY"
        } else {
            "bigserial PRIMARY KEY"
        };
        raw::execute(&format!("CREATE TABLE xb_enc_books (id {pk}, name text)"))
            .run()
            .on(&db)
            .await?;
        let book = Book::new()
            .set(
                Book::name,
                Some(Encrypted::<Det>::from_utf8_lossy(b"Hello \x93\xfa")),
            )
            .create()
            .on(&db)
            .await?;
        let book = Book::find(book.id).on(&db).await?;
        assert_eq!(book.name.unwrap().0, "Hello \u{FFFD}\u{FFFD}");
        // Deterministic: the same text, spelled as a string, finds the same row.
        let found = Book::filter(Book::name.eq(Encrypted::<Det>::new("Hello \u{FFFD}\u{FFFD}")))
            .count()
            .on(&db)
            .await?;
        assert_eq!(found, 1);
        // What the table holds is ciphertext, not the replaced text.
        let (stored,) = raw::query::<(String,)>("SELECT name FROM xb_enc_books")
            .one()
            .on(&db)
            .await?;
        assert!(!stored.contains("Hello"), "{stored}");
    }
    Ok(())
}
