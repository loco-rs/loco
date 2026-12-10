//! Shared helpers of the encryption ports.
use loco_orm::crypto::{Digest, EncryptionError, ErrorKind, Header, Key, KeyGenerator, Message};
use serde_json::{json, Value};

/// Rails' test configuration (`cases/helper.rb`): `key_derivation_salt: "testing key derivation salt"`.
pub const SALT: &str = "testing key derivation salt";

/// Rails' class for the error kind (`ActiveRecord::Encryption::Errors::*`).
pub fn class_of(kind: ErrorKind) -> &'static str {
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

/// `assert_raises(class)` at `key`: the port's call returned an `Err` of the kind Rails' class names.
#[track_caller]
pub fn raises<T: std::fmt::Debug>(key: &str, class: &str, result: Result<T, EncryptionError>) {
    // `ArgumentError` is how Rails spells a bad key length; loco-orm's `Configuration` covers both.
    let held = result.as_ref().err().is_some_and(|e| {
        class_of(e.kind()) == class
            || (class == "ArgumentError" && e.kind() == ErrorKind::Configuration)
    });
    loco_orm_conformance::prelude::check_raised(key, class, held);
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
