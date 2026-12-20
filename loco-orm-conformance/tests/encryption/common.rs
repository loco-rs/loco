//! Shared helpers of the encryption ports.
use loco_orm::crypto::{Digest, EncryptionError, ErrorKind, Header, Key, KeyGenerator, Message};
use serde_json::{json, Value};

/// Rails' test configuration (`cases/helper.rb`): `key_derivation_salt: "testing key derivation salt"`.
pub const SALT: &str = "testing key derivation salt";

/// Rails' class for the error kind (`ActiveRecord::Encryption::Errors::*`).
#[allow(dead_code)]
pub const fn class_of(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::EncryptedContentIntegrity => {
            "ActiveRecord::Encryption::Errors::EncryptedContentIntegrity"
        }
        ErrorKind::Decryption => "ActiveRecord::Encryption::Errors::Decryption",
        ErrorKind::Encryption => "ActiveRecord::Encryption::Errors::Encryption",
        ErrorKind::Configuration => "ActiveRecord::Encryption::Errors::Configuration",
        ErrorKind::Encoding => "ActiveRecord::Encryption::Errors::Encoding",
    }
}

/// The label `oracle/mappings.toml` gives the Rust side of an `Errors::*` class.
pub const fn label_of(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::EncryptedContentIntegrity => "encrypted_content_integrity",
        ErrorKind::Decryption => "decryption",
        ErrorKind::Encryption => "encryption",
        ErrorKind::Configuration => "configuration",
        ErrorKind::Encoding => "encoding",
    }
}

/// `assert_raises(class)` at `key`: the port's call returned an `Err` the class maps to.
#[track_caller]
#[allow(
    clippy::needless_pass_by_value,
    reason = "every caller passes a temporary it no longer needs"
)]
pub fn raises<T: std::fmt::Debug>(key: &str, class: &str, result: Result<T, EncryptionError>) {
    let got = result.as_ref().err().map(|e| label_of(e.kind()));
    loco_orm_conformance::prelude::check_raised(key, class, got);
}

/// The generator `ActiveRecord::Encryption.key_generator` is in Rails' tests.
pub fn generator() -> KeyGenerator {
    KeyGenerator::new(SALT, Digest::Sha1)
}

/// A header as the text Rails compares (`"value 1"`); bytes as their characters.
pub fn text(h: Option<&loco_orm::crypto::Header>) -> Option<String> {
    use loco_orm::crypto::Header;
    match h? {
        Header::Str(s) => Some(s.clone()),
        Header::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
        other => panic!("not text: {other:?}"),
    }
}

/// A `Key` with a derived secret (the tests' `@key` / `@secret_key`).
pub fn key(password: &str) -> Key {
    Key::derive_from(password, SALT)
}

pub fn string(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

/// `build_message` of `message_serializer_test.rb`: a payload and a header.
pub fn built() -> Message {
    let mut m = Message::new(Some(b"some payload".to_vec()));
    m.add_header("some_header", "some value").unwrap();
    m
}

/// `message.headers[:other_message] = Message.new(..)` (`message_serializer_test.rb:18`).
pub fn built_nested() -> Message {
    let mut inner = Message::new(Some(b"some other secret payload".to_vec()));
    inner.add_header("some_header", "some other value").unwrap();
    let mut m = built();
    m.add_header("other_message", Header::Message(Box::new(inner)))
        .unwrap();
    m
}

/// `build_keys(count)` of `encryption/helper.rb`: keys derived from `"some secret {i}"`.
pub fn build_keys(count: usize) -> Vec<Key> {
    (0..count)
        .map(|i| Key::new(generator().derive_key_from(&format!("some secret {i}"), 32)))
        .collect()
}
