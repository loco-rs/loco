//! One test per Rails encryption primitive row (cipher, key, `key_generator`, encryptor, null /
//! encrypting-only / read-only encryptors, scheme; D912). Names follow the Rails test names.
//! Rows that Rust's types decide (non-string payloads, forbidden classes, encodings) are noted
//! in `research/orm-eval/state/ENCRYPTION-PRIMITIVES.md`.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]
use loco_orm::crypto::*;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

fn k(p: &str) -> Key {
    Key::derive_from(p, "salt")
}

// ---- cipher_test.rb
#[test]
fn cipher__encrypts_returns_a_encrypted_test_that_can_be_decrypted_with_the_same_key() {
    let key = k("a");
    let m = Cipher::encrypt(b"Some text to be encrypted", &key.secret, false).unwrap();
    assert_ne!(m.payload.as_deref().unwrap(), b"Some text to be encrypted");
    assert_eq!(
        Cipher::decrypt(&m, &[&key.secret]).unwrap(),
        b"Some text to be encrypted"
    );
}
#[test]
fn cipher__by_default_encrypts_uses_random_initialization_vectors_for_each_encryption_operation() {
    let key = k("a");
    let a = Cipher::encrypt(b"x", &key.secret, false).unwrap();
    let b = Cipher::encrypt(b"x", &key.secret, false).unwrap();
    assert_ne!(a.headers.iv(), b.headers.iv());
}
#[test]
fn cipher__deterministic_encryption_with_deterministic_param() {
    let key = k("a");
    let a = Cipher::encrypt(b"x", &key.secret, true).unwrap();
    assert_eq!(a, Cipher::encrypt(b"x", &key.secret, true).unwrap());
    assert_ne!(a, Cipher::encrypt(b"y", &key.secret, true).unwrap());
}
#[test]
fn cipher__raises_an_ArgumentError_when_provided_a_key_with_the_wrong_length() {
    let e = Cipher::encrypt(b"x", &[1u8; 16], false).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Configuration);
}
#[test]
fn cipher__iv_length_returns_the_iv_length_of_the_cipher() {
    assert_eq!(Cipher::iv_length(), 12);
}
#[test]
fn cipher__generates_different_ciphertexts_on_different_invocations_with_the_same_key() {
    let key = k("a");
    let a = Cipher::encrypt(b"x", &key.secret, false).unwrap();
    let b = Cipher::encrypt(b"x", &key.secret, false).unwrap();
    assert_ne!(a.payload, b.payload);
}
#[test]
fn cipher__decrypt_can_work_with_multiple_keys() {
    let (a, b) = (k("a"), k("b"));
    let m = Cipher::encrypt(b"x", &b.secret, false).unwrap();
    assert_eq!(Cipher::decrypt(&m, &[&a.secret, &b.secret]).unwrap(), b"x");
}
#[test]
fn cipher__decrypt_will_raise_a_decryption_error_when_none_of_the_keys_works() {
    let m = Cipher::encrypt(b"x", &k("b").secret, false).unwrap();
    let e = Cipher::decrypt(&m, &[&k("a").secret, &k("c").secret]).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Decryption);
}
#[test]
fn cipher__keep_encoding_from_the_source_string() {
    // Rust strings are UTF-8 end to end: bytes in, the same bytes out.
    let key = k("a");
    let text = "ünï".as_bytes();
    let m = Cipher::encrypt(text, &key.secret, false).unwrap();
    assert_eq!(
        String::from_utf8(Cipher::decrypt(&m, &[&key.secret]).unwrap()).unwrap(),
        "ünï"
    );
}
#[test]
fn cipher__can_encode_unicode_strings_with_emojis() {
    let key = k("a");
    let text = "Getting around 🚀 and 🌍";
    let m = Cipher::encrypt(text.as_bytes(), &key.secret, false).unwrap();
    assert_eq!(
        Cipher::decrypt(&m, &[&key.secret]).unwrap(),
        text.as_bytes()
    );
}

// ---- key_test.rb
#[test]
fn key__a_key_can_store_a_secret_and_public_tags() {
    let mut key = Key::new(b"secret".to_vec());
    key.public_tags.add("key", "baz").unwrap();
    assert_eq!(key.secret, b"secret");
    assert_eq!(key.public_tags.get("key"), Some(&Header::Str("baz".into())));
}
#[test]
fn key__derive_from_instantiates_a_key_with_its_secret_derived_from_the_passed_password() {
    let key = Key::derive_from("some password", "salt");
    assert_eq!(key.secret.len(), Cipher::KEY_LEN);
    assert_eq!(
        key.secret,
        KeyGenerator::new("salt", Digest::Sha256).derive_key_from("some password", 32)
    );
}

// ---- key_generator_test.rb
#[test]
fn key_generator__random_keys_use_the_cipher_key_length_by_default() {
    assert_eq!(KeyGenerator::random_key(Cipher::KEY_LEN).len(), 32);
}
#[test]
fn key_generator__random_keys_with_a_custom_length() {
    assert_eq!(KeyGenerator::random_key(8).len(), 8);
    assert_ne!(KeyGenerator::random_key(8), KeyGenerator::random_key(8));
}
#[test]
fn key_generator__random_hex_keys_use_the_cipher_key_length_by_default() {
    let h = KeyGenerator::random_hex_key(Cipher::KEY_LEN);
    assert_eq!(h.len(), 64);
    assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
}
#[test]
fn key_generator__random_hex_keys_with_a_custom_length() {
    assert_eq!(KeyGenerator::random_hex_key(5).len(), 10);
}
#[test]
fn key_generator__derive_keys_using_the_configured_digest_algorithm() {
    let a = KeyGenerator::new("s", Digest::Sha256).derive_key_from("p", 32);
    let b = KeyGenerator::new("s", Digest::Sha512).derive_key_from("p", 32);
    assert_ne!(a, b);
    assert_eq!(
        b,
        KeyGenerator::new("s", Digest::Sha512).derive_key_from("p", 32)
    );
}
#[test]
fn key_generator__derive_key_uses_the_cipher_key_length_by_default() {
    assert_eq!(
        KeyGenerator::new("s", Digest::Sha256)
            .derive_key_from("p", Cipher::KEY_LEN)
            .len(),
        32
    );
}
#[test]
fn key_generator__derive_key_with_a_custom_length() {
    assert_eq!(
        KeyGenerator::new("s", Digest::Sha256)
            .derive_key_from("p", 12)
            .len(),
        12
    );
}

// ---- encryptor_test.rb
const fn enc() -> ContentEncryptor<Zlib> {
    ContentEncryptor::new(true)
}
#[test]
fn encryptor__encrypt_and_decrypt_a_string() {
    let key = k("a");
    let t = TextEncryptor::encrypt(&enc(), b"Some text", &key, false).unwrap();
    assert_eq!(
        TextEncryptor::decrypt(&enc(), &t, &[key]).unwrap(),
        b"Some text"
    );
}
#[test]
fn encryptor__decrypt_an_invalid_string_will_raise_a_decryption_error() {
    let e = TextEncryptor::decrypt(&enc(), "Some text", &[k("a")]).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Decryption);
}
#[test]
fn encryptor__decrypt_an_encrypted_text_with_an_invalid_key_will_raise_a_decryption_error() {
    let t = TextEncryptor::encrypt(&enc(), b"x", &k("a"), false).unwrap();
    assert_eq!(
        TextEncryptor::decrypt(&enc(), &t, &[k("b")])
            .unwrap_err()
            .kind(),
        ErrorKind::Decryption
    );
}
#[test]
fn encryptor__if_an_encryption_error_happens_when_encrypting_it_should_raise() {
    let e = TextEncryptor::encrypt(&enc(), b"x", &Key::new(vec![1; 5]), false).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Configuration);
}
#[test]
fn encryptor__content_is_compressed() {
    let long = "a".repeat(500);
    let m = enc()
        .encrypt_message(long.as_bytes(), &k("a"), false)
        .unwrap();
    assert!(m.payload.unwrap().len() < long.len());
}
#[test]
fn encryptor__content_is_not_compressed_when_disabled() {
    let long = "a".repeat(500);
    let m = ContentEncryptor::<Zlib>::new(false)
        .encrypt_message(long.as_bytes(), &k("a"), false)
        .unwrap();
    assert_eq!(m.payload.unwrap().len(), long.len());
}
#[test]
fn encryptor__store_custom_metadata_with_the_encrypted_data_accessible_by_the_key_provider() {
    let mut key = k("a");
    key.public_tags.add("key", "baz").unwrap();
    let m = enc().encrypt_message(b"x", &key, false).unwrap();
    assert_eq!(m.headers.get("key"), Some(&Header::Str("baz".into())));
}
#[test]
fn encryptor__encrypted_returns_whether_the_passed_text_is_encrypted() {
    let t = TextEncryptor::encrypt(&enc(), b"x", &k("a"), false).unwrap();
    assert!(enc().encrypted(&t));
    assert!(!enc().encrypted("x"));
}
#[test]
fn encryptor__decrypt_respects_encoding_even_when_compression_is_used() {
    let long = "é".repeat(300);
    let t = TextEncryptor::encrypt(&enc(), long.as_bytes(), &k("a"), false).unwrap();
    let back = TextEncryptor::decrypt(&enc(), &t, &[k("a")]).unwrap();
    assert_eq!(String::from_utf8(back).unwrap(), long);
}
struct Reverse;
impl Compressor for Reverse {
    fn deflate(d: &[u8]) -> Vec<u8> {
        d.iter().rev().copied().collect()
    }
    fn inflate(d: &[u8]) -> Res<Vec<u8>> {
        Ok(d.iter().rev().copied().collect())
    }
}
#[test]
fn encryptor__accept_a_custom_compressor() {
    let e = ContentEncryptor::<Reverse>::new(true);
    let long = "abc".repeat(100);
    let m = e.encrypt_message(long.as_bytes(), &k("a"), false).unwrap();
    assert!(m.headers.compressed());
    assert_eq!(e.decrypt_message(&m, &[k("a")]).unwrap(), long.as_bytes());
}

// ---- null_encryptor_test.rb, encrypting_only_encryptor_test.rb, read_only_null_encryptor_test.rb
#[test]
fn null_encryptor__encrypt_decrypt_and_encrypted_pass_data_through() {
    assert_eq!(
        NullEncryptor.encrypt(b"Some text", &k("a"), false).unwrap(),
        "Some text"
    );
    assert_eq!(
        NullEncryptor.decrypt("Some text", &[]).unwrap(),
        b"Some text"
    );
    assert!(!NullEncryptor.encrypted("Some text"));
}
#[test]
fn encrypting_only_encryptor__decrypt_returns_the_passed_data_and_encrypt_encrypts() {
    let e = EncryptingOnly(ContentEncryptor::<Zlib>::new(true));
    assert_eq!(e.decrypt("Some text", &[]).unwrap(), b"Some text");
    assert_ne!(
        e.encrypt(b"Some text", &k("a"), false).unwrap(),
        "Some text"
    );
}
#[test]
fn read_only_null_encryptor__decrypt_returns_the_message_and_encrypt_raises() {
    assert_eq!(
        ReadOnlyNull.decrypt("Some text", &[]).unwrap(),
        b"Some text"
    );
    assert_eq!(
        ReadOnlyNull
            .encrypt(b"x", &k("a"), false)
            .unwrap_err()
            .kind(),
        ErrorKind::Encryption
    );
}

// ---- scheme_test.rb: config is validated when the encryptor is built; compress is honoured
#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
fn cfg(extra: serde_json::Value) -> serde_json::Result<EncryptionConfig> {
    let mut v =
        serde_json::json!({"primary_key":"p","deterministic_key":"d","key_derivation_salt":"s"});
    v.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(v)
}
#[test]
fn scheme__validates_config_options_when_using_encrypted_attributes() {
    assert!(
        serde_json::from_value::<EncryptionConfig>(serde_json::json!({"primary_key":"p"})).is_err()
    );
    assert!(Encryptor::new(&cfg(serde_json::json!({"primary_key": ""})).unwrap()).is_err());
}
static LONG: OnceLock<Encryptor> = OnceLock::new();
static SHORT: OnceLock<Encryptor> = OnceLock::new();
pub struct Compressing;
impl Scheme for Compressing {
    fn encryptor() -> &'static Encryptor {
        LONG.get_or_init(|| Encryptor::new(&cfg(serde_json::json!({})).unwrap()).unwrap())
    }
}
pub struct Plain;
impl Scheme for Plain {
    fn encryptor() -> &'static Encryptor {
        SHORT.get_or_init(|| {
            Encryptor::new(&cfg(serde_json::json!({"compress": false})).unwrap()).unwrap()
        })
    }
}
#[test]
fn scheme__should_create_a_encryptor_well_when_compressor_is_given_or_compress_is_false() {
    let long = "a".repeat(600);
    let a = Encrypted::<Compressing>::ciphertext_for(&long).unwrap();
    let b = Encrypted::<Plain>::ciphertext_for(&long).unwrap();
    assert!(a.len() < b.len());
    assert_eq!(Encrypted::<Compressing>::decrypt_text(&a).unwrap(), long);
}
