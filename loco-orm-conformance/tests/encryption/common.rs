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

/// What `assert_ciphertext_decrypts_to` and the `assert_equal` after it look at, for one attribute.
pub struct Seen {
    /// `model.public_send(attribute)`.
    pub value: Value,
    /// `model.read_attribute(attribute)`.
    pub held: Value,
    /// `model.read_attribute_before_type_cast(attribute)`: the text in the column.
    pub stored: Value,
    /// The stored text decrypted by the attribute's scheme.
    pub opened: Value,
}

/// One round of `assert_encrypted_attribute` (`encryption/helper.rb:18`), from occurrence `occ` of `line`.
#[track_caller]
pub fn check_seen(line: &str, occ: usize, seen: &Seen) {
    use loco_orm_conformance::prelude::{check, check_held};
    let differs = [
        seen.value != seen.stored && !seen.stored.is_null(),
        seen.held != seen.stored && !seen.stored.is_null(),
    ];
    check_held(&format!("{line}#{occ}"), &["refute_equal"], differs[0]);
    check_held(
        &format!("{line}#{}", occ + 1),
        &["refute_equal"],
        differs[1],
    );
    // `assert_equal model.read_attribute(attribute_name), cleartext`: both sides are Rails' recorded value.
    let same = (seen.held == seen.opened).then_some(&seen.opened);
    check(&format!("{line}#{}", occ + 2), &same);
    check(&format!("{line}#{}", occ + 3), &seen.value);
}

/// `assert_encrypted_attribute(record, attribute, _)` of a persisted record: `record` as it is, then as `reload`
/// reads it. `$value` reads the attribute, `$column` the stored value from the row of `$disk`, `$open` decrypts it.
macro_rules! assert_encrypted_attribute {
    ($line:expr, $tx:expr, $record:expr, $disk:ident, $value:expr, $column:expr, $open:expr $(,)?) => {
        assert_encrypted_attribute!($line, $tx, $record, $disk, $value, $value, $column, $open)
    };
    ($line:expr, $tx:expr, $record:expr, $disk:ident, $value:expr, $held:expr, $column:expr, $open:expr $(,)?) => {{
        let now = &$record;
        let reloaded = now.reload().on($tx).await.unwrap();
        for (occ, record) in [(0, now), (4, &reloaded)] {
            let row = $disk::find(Id::new(*now.id.get())).on($tx).await.unwrap();
            let stored = $column(&row);
            $crate::common::check_seen(
                $line,
                occ,
                &$crate::common::Seen {
                    value: loco_orm_conformance::ser::Ser::ser(&$value(record)),
                    held: loco_orm_conformance::ser::Ser::ser(&$held(record)),
                    stored: loco_orm_conformance::ser::Ser::ser(&stored),
                    opened: loco_orm_conformance::ser::Ser::ser(&$open(&stored)),
                },
            );
        }
    }};
}
pub(crate) use assert_encrypted_attribute;

/// `assert_ciphertext_decrypts_to`: three assertions from occurrence 0 of `line`. `value` is what the record's
/// attribute reads as, `opened` the decrypted `ciphertext`.
#[track_caller]
pub fn ciphertext_decrypts_to(line: &str, value: &str, ciphertext: &str, opened: &str) {
    use loco_orm_conformance::prelude::{check, check_held};
    for occ in 0..2 {
        check_held(
            &format!("{line}#{occ}"),
            &["refute_equal"],
            value != ciphertext,
        );
    }
    check(
        &format!("{line}#2"),
        &(value == opened).then(|| opened.to_owned()),
    );
}

/// Whether reading a column failed with Rails' `Errors::Decryption`: the label `oracle/mappings.toml` gives it.
pub fn unreadable<T>(read: &loco_orm::Result<T>) -> Option<&'static str> {
    match read {
        Err(loco_orm::Error::Decode { message, .. })
            if message.contains("decrypt") || message.contains("not an encrypted message") =>
        {
            Some("decryption")
        }
        _ => None,
    }
}

/// `assert_raises(Errors::Decryption) { record.attribute }`: a column is decrypted as its row is read.
#[track_caller]
pub fn check_unreadable<T>(key: &str, read: &loco_orm::Result<T>) {
    loco_orm_conformance::prelude::check_raised(
        key,
        "ActiveRecord::Encryption::Errors::Decryption",
        unreadable(read),
    );
}
