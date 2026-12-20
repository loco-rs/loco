//! D1838: `KeyGenerator::derive_key_from` is Rails' `ActiveSupport::KeyGenerator#generate_key`
//! (PBKDF2-HMAC, 2^16 iterations, `key_generator.rb`), so a key derived here equals the key
//! Rails derives from the same password and salt. The expected hex strings come from
//! `ruby -ropenssl -e 'puts OpenSSL::PKCS5.pbkdf2_hmac("some password", "salt", 65536, 32, OpenSSL::Digest::SHA256.new).unpack1("H*")'` (and SHA1 / SHA512 with 70 bytes) in Ruby 3.3.6.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::crypto::{Digest, Key, KeyGenerator};

#[allow(
    clippy::format_collect,
    reason = "test-only string building; fmt::Write would add an import for no gain"
)]
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn sha1_matches_rails() {
    let key = KeyGenerator::new("salt", Digest::Sha1).derive_key_from("some password", 32);
    assert_eq!(
        hex(&key),
        "f8af9651be699c414fc63364bc1ed315e8fbb0dafbd6512c85e971fcada0106e"
    );
}

#[test]
fn sha256_matches_rails() {
    let key = KeyGenerator::new("salt", Digest::Sha256).derive_key_from("some password", 32);
    assert_eq!(
        hex(&key),
        "faf49a00708eb9ec7ad65d27047c4a6e762700881a54531a0a142dbd5c99bc50"
    );
}

#[test]
fn sha512_spans_blocks_like_rails() {
    // 70 bytes is two PBKDF2 blocks of SHA-512's 64.
    let key = KeyGenerator::new("salt", Digest::Sha512).derive_key_from("some password", 70);
    assert_eq!(
        hex(&key),
        "187d62f91e9b748a91e7924c69529c52da612dbcc229dae327ecdd5317b13484d6924760f28103809d0fdab661ab158215ec386dca3dfa4520d95a842bb2b7b61a42981bfa61"
    );
}

#[test]
fn key_derive_from_uses_sha256() {
    // `Key.derive_from` with `hash_digest_class` SHA-256 (a `load_defaults` 7.1+ app).
    let key = Key::derive_from("some password", "salt");
    assert_eq!(
        hex(&key.secret),
        "faf49a00708eb9ec7ad65d27047c4a6e762700881a54531a0a142dbd5c99bc50"
    );
}

#[test]
fn deterministic_ciphertext_matches_activerecord_encryption() {
    // From Rails 8.1.4.1 in Ruby 3.3.6, `ActiveRecord::Encryption::Cipher::Aes256Gcm.new(key,
    // deterministic: true).encrypt("hello world")` with `key` the SHA-256 derivation above.
    use loco_orm::crypto::Cipher;
    let key = KeyGenerator::new("salt", Digest::Sha256).derive_key_from("some password", 32);
    let message = Cipher::encrypt(b"hello world", &key, true).unwrap();
    assert_eq!(
        hex(&message.payload.clone().unwrap()),
        "e924940436ea18ef430fcf"
    );
    assert_eq!(
        hex(message.headers.iv().unwrap()),
        "267e6c7677f1a1aee558a03b"
    );
    assert_eq!(
        hex(message.headers.auth_tag().unwrap()),
        "e3f41fe45ee7f4956eb869f6a3b80ee2"
    );
}
