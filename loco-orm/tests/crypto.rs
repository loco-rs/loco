#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
//! The encryption primitives (D910).
use loco_orm::crypto::*;

fn key() -> Key {
    Key::derive_from("secret", "salt")
}

#[test]
fn cipher_round_trips_and_deterministic_is_stable() {
    let k = key();
    let m = Cipher::encrypt(b"hello", &k.secret, false).unwrap();
    assert_eq!(Cipher::decrypt(&m, &[&k.secret]).unwrap(), b"hello");
    assert_eq!(m.headers.iv().unwrap().len(), Cipher::iv_length());
    let a = Cipher::encrypt(b"hello", &k.secret, true).unwrap();
    let b = Cipher::encrypt(b"hello", &k.secret, true).unwrap();
    assert_eq!(a, b);
    assert_ne!(
        m.payload,
        Cipher::encrypt(b"hello", &k.secret, false).unwrap().payload
    );
}

#[test]
fn cipher_rejects_bad_keys_tampering_and_missing_headers() {
    let k = key();
    assert_eq!(
        Cipher::encrypt(b"x", b"short", false).unwrap_err().kind(),
        ErrorKind::Configuration
    );
    let mut m = Cipher::encrypt(b"hello", &k.secret, false).unwrap();
    let other = Key::derive_from("other", "salt");
    assert_eq!(
        Cipher::decrypt(&m, &[&other.secret]).unwrap_err().kind(),
        ErrorKind::Decryption
    );
    assert!(Cipher::decrypt(&m, &[&other.secret, &k.secret]).is_ok());
    m.payload.as_mut().unwrap()[0] ^= 1;
    assert!(Cipher::decrypt(&m, &[&k.secret]).is_err());
    assert!(Cipher::decrypt(&Message::new(Some(vec![1])), &[&k.secret]).is_err());
}

#[test]
fn key_generator_and_derivation() {
    assert_eq!(KeyGenerator::random_key(32).len(), 32);
    assert_eq!(KeyGenerator::random_hex_key(16).len(), 32);
    assert_ne!(KeyGenerator::random_key(32), KeyGenerator::random_key(32));
    assert_eq!(Key::derive_from("p", "s"), Key::derive_from("p", "s"));
    assert_ne!(Key::derive_from("p", "s"), Key::derive_from("p", "t"));
    let g = KeyGenerator::new("s", Digest::Sha512);
    assert_eq!(g.derive_key_from("p", 32).len(), 32);
}

#[test]
fn properties_cannot_be_overridden() {
    let mut p = Properties::new();
    p.add("a", "x").unwrap();
    assert_eq!(
        p.add("a", "y").unwrap_err().kind(),
        ErrorKind::EncryptedContentIntegrity
    );
    p.add("n", 3i64).unwrap();
    p.add("b", true).unwrap();
    assert_eq!(p.len(), 3);
    let mut m = Message::new(None);
    m.add_headers(&p).unwrap();
    assert!(m.add_header("a", "z").is_err());
}

#[test]
fn serializer_round_trip_and_rejections() {
    let mut m = Message::new(Some(b"abc".to_vec()));
    m.add_header(IV, Header::Bytes(vec![1; 12])).unwrap();
    m.add_header("x", "text").unwrap();
    let mut inner = Message::new(Some(b"in".to_vec()));
    inner.add_header("k", 7i64).unwrap();
    m.add_header("nested", Header::Message(Box::new(inner)))
        .unwrap();
    let text = JsonSerializer::dump(&m);
    assert_eq!(JsonSerializer::load(&text).unwrap(), m);
    for bad in ["[1]", r#"{"p":1}"#] {
        assert_eq!(
            JsonSerializer::load(bad).unwrap_err().kind(),
            ErrorKind::Decryption,
            "{bad}"
        );
    }
    // Rails `MessageSerializer#load`: text that is not JSON, or a payload that is not base64, is
    // `Errors::Encoding` (the encryptor turns it into Decryption, D2121).
    for bad in ["not json", r#"{"p":"!!"}"#] {
        assert_eq!(
            JsonSerializer::load(bad).unwrap_err().kind(),
            ErrorKind::Encoding,
            "{bad}"
        );
    }
    // Rails: a hash without `p` is refused, an empty message dumps `{"p":null,"h":{}}` and loads back.
    let empty = Message::new(None);
    let dumped: serde_json::Value = serde_json::from_str(&JsonSerializer::dump(&empty)).unwrap();
    assert_eq!(dumped, serde_json::json!({"p": null, "h": {}}));
    assert_eq!(JsonSerializer::load(r#"{"p":null,"h":{}}"#).unwrap(), empty);
    assert_eq!(
        JsonSerializer::load("{}").unwrap_err().kind(),
        ErrorKind::Decryption
    );
    assert!(JsonSerializer::load(r#"{"p":"YQ==","extra":1}"#).is_ok());
    // Only one level of nesting.
    let deep = r#"{"p":"YQ==","h":{"a":{"p":"YQ==","h":{"b":{"p":"YQ=="}}}}}"#;
    assert!(JsonSerializer::load(deep).is_err());
}

#[test]
fn content_encryptor_compresses_long_payloads_and_merges_public_tags() {
    let mut k = key();
    k.public_tags.add("tag", "v").unwrap();
    let enc = ContentEncryptor::<Zlib>::new(true);
    let long = "a".repeat(500);
    let m = enc.encrypt_message(long.as_bytes(), &k, false).unwrap();
    assert!(m.headers.compressed());
    assert!(m.payload.as_ref().unwrap().len() < 500);
    assert!(m.headers.contains("tag"));
    assert_eq!(
        enc.decrypt_message(&m, std::slice::from_ref(&k)).unwrap(),
        long.as_bytes()
    );
    let short = enc.encrypt_message(b"hi", &k, false).unwrap();
    assert!(!short.headers.compressed());
    let off = ContentEncryptor::<Zlib>::new(false);
    assert!(!off
        .encrypt_message(long.as_bytes(), &k, false)
        .unwrap()
        .headers
        .compressed());
    let text = TextEncryptor::encrypt(&enc, b"hi", &k, false).unwrap();
    assert!(enc.is_encrypted(&text));
    assert!(!enc.is_encrypted("plain"));
}

#[test]
fn null_and_partial_encryptors() {
    let k = key();
    assert_eq!(NullEncryptor.encrypt(b"x", &k, false).unwrap(), "x");
    assert_eq!(
        NullEncryptor
            .decrypt("x", std::slice::from_ref(&k))
            .unwrap(),
        b"x"
    );
    let only = EncryptingOnly(ContentEncryptor::<Zlib>::new(true));
    let sealed = only.encrypt(b"x", &k, false).unwrap();
    assert_ne!(sealed, "x");
    assert_eq!(
        only.decrypt(&sealed, std::slice::from_ref(&k)).unwrap(),
        sealed.as_bytes()
    );
    assert_eq!(
        ReadOnlyNull.encrypt(b"x", &k, false).unwrap_err().kind(),
        ErrorKind::Encryption
    );
    assert_eq!(ReadOnlyNull.decrypt("x", &[k]).unwrap(), b"x");
}
