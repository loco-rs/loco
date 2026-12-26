//! One test per Rails encryption primitive row, named after the Rails test:
//! `aes256_gcm`, cipher, configurable, encryptors, key, `key_generator`, message, message
//! serializers (JSON and `MessagePack`), properties and scheme. Rows Rust's types decide are
//! listed in `enc_rows_primitives.impossible.txt`. The primitives are pure Rust: no database.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    non_snake_case
)]
use loco_orm::crypto::*;
use loco_orm::encryption::OneOrMany;
use loco_orm::encryption_context::{self, with_encryption_context_sync, EncryptionContext, Mode};
use loco_orm::msgpack::MessagePackSerializer;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Previous, Scheme};
use std::sync::OnceLock;

fn k(p: &str) -> Key {
    Key::derive_from(p, "salt")
}

const fn enc() -> ContentEncryptor<Zlib> {
    ContentEncryptor::new(true)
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

fn sample() -> Message {
    let mut m = Message::new(Some(b"some payload".to_vec()));
    m.add_header(IV, Header::Bytes(vec![7; 12])).unwrap();
    m.add_header("note", "text").unwrap();
    m.add_header("count", 5i64).unwrap();
    m.add_header("flag", true).unwrap();
    m
}

fn nested() -> Message {
    let mut inner = Message::new(Some(b"inner".to_vec()));
    inner.add_header("k", "v").unwrap();
    let mut m = Message::new(Some(b"outer".to_vec()));
    m.add_header("encrypted_key", Header::Message(Box::new(inner)))
        .unwrap();
    m
}

#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
fn cfg_of(extra: serde_json::Value) -> EncryptionConfig {
    let mut v =
        serde_json::json!({"primary_key":"p","deterministic_key":"d","key_derivation_salt":"s"});
    v.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    serde_json::from_value(v).unwrap()
}

static LONG: OnceLock<Encryptor> = OnceLock::new();
static SHORT: OnceLock<Encryptor> = OnceLock::new();
struct Compressing;
impl Scheme for Compressing {
    fn encryptor() -> &'static Encryptor {
        LONG.get_or_init(|| Encryptor::new(&cfg_of(serde_json::json!({}))).unwrap())
    }
}
struct Plain;
impl Scheme for Plain {
    fn encryptor() -> &'static Encryptor {
        SHORT.get_or_init(|| {
            Encryptor::new(&cfg_of(serde_json::json!({"compress": false}))).unwrap()
        })
    }
}

#[test]
fn encryption__cipher__aes256_gcm__test_encrypts_strings() {
    let key = k("a");
    let m = Cipher::encrypt(b"Some clear text", &key.secret, false).unwrap();
    assert_ne!(m.payload.as_deref().unwrap(), b"Some clear text");
    assert_eq!(
        Cipher::decrypt(&m, &[&key.secret]).unwrap(),
        b"Some clear text"
    );
}

#[test]
fn encryption__cipher__aes256_gcm__test_works_with_empty_strings() {
    let key = k("a");
    let m = Cipher::encrypt(b"", &key.secret, false).unwrap();
    assert_eq!(Cipher::decrypt(&m, &[&key.secret]).unwrap(), b"");
}

#[test]
fn encryption__cipher__aes256_gcm__test_uses_non_deterministic_encryption_by_default() {
    let key = k("a");
    let a = Cipher::encrypt(b"Some text", &key.secret, false).unwrap();
    let c = Cipher::encrypt(b"Some text", &key.secret, false).unwrap();
    assert_ne!(a.payload, c.payload);
}

#[test]
fn encryption__cipher__aes256_gcm__test_in_deterministic_mode_it_generates_the_same_ciphertext_for_the_same_inputs(
) {
    let key = k("a");
    let enc = |t: &[u8]| Cipher::encrypt(t, &key.secret, true).unwrap();
    assert_eq!(
        Cipher::decrypt(&enc(b"Some clear text"), &[&key.secret]).unwrap(),
        b"Some clear text"
    );
    assert_eq!(enc(b"Some text").payload, enc(b"Some text").payload);
    assert_ne!(enc(b"Some text").payload, enc(b"Some other text").payload);
}

#[test]
fn encryption__cipher__aes256_gcm__test_it_generates_different_ivs_for_different_ciphertexts() {
    let key = k("a");
    let enc = |t: &[u8]| Cipher::encrypt(t, &key.secret, true).unwrap();
    assert_eq!(
        enc(b"Some text").headers.iv(),
        enc(b"Some text").headers.iv()
    );
    assert_ne!(
        enc(b"Some text").headers.iv(),
        enc(b"Some other text").headers.iv()
    );
}

#[test]
fn encryption__cipher__test_encrypts_returns_a_encrypted_test_that_can_be_decrypted_with_the_same_key(
) {
    let key = k("a");
    let m = Cipher::encrypt(b"Some text to be encrypted", &key.secret, false).unwrap();
    assert_ne!(m.payload.as_deref().unwrap(), b"Some text to be encrypted");
    assert_eq!(
        Cipher::decrypt(&m, &[&key.secret]).unwrap(),
        b"Some text to be encrypted"
    );
}

#[test]
fn encryption__cipher__test_by_default_encrypts_uses_random_initialization_vectors_for_each_encryption_operation(
) {
    let key = k("a");
    let a = Cipher::encrypt(b"x", &key.secret, false).unwrap();
    let c = Cipher::encrypt(b"x", &key.secret, false).unwrap();
    assert_ne!(a.headers.iv(), c.headers.iv());
}

#[test]
fn encryption__cipher__test_deterministic_encryption_with_deterministic_param() {
    let key = k("a");
    let a = Cipher::encrypt(b"x", &key.secret, true).unwrap();
    assert_eq!(a, Cipher::encrypt(b"x", &key.secret, true).unwrap());
    assert_ne!(a, Cipher::encrypt(b"y", &key.secret, true).unwrap());
}

#[test]
fn encryption__cipher__test_raises_an_argumenterror_when_provided_a_key_with_the_wrong_length() {
    let e = Cipher::encrypt(b"x", &[1u8; 16], false).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Configuration);
}

#[test]
fn encryption__cipher__test_iv_length_returns_the_iv_length_of_the_cipher() {
    assert_eq!(Cipher::iv_length(), 12);
}

#[test]
fn encryption__cipher__test_generates_different_ciphertexts_on_different_invocations_with_the_same_key_not_deterministic(
) {
    let key = k("a");
    // Rails compares the two whole encrypted messages (payload and headers: the random IV and the auth tag) of
    // "clean text"; one byte of ciphertext alone would collide one time in 256.
    let a = Cipher::encrypt(b"clean text", &key.secret, false).unwrap();
    let c = Cipher::encrypt(b"clean text", &key.secret, false).unwrap();
    assert_ne!(a, c);
}

#[test]
fn encryption__cipher__test_decrypt_can_work_with_multiple_keys() {
    let (a, c) = (k("a"), k("b"));
    let m = Cipher::encrypt(b"x", &c.secret, false).unwrap();
    assert_eq!(Cipher::decrypt(&m, &[&a.secret, &c.secret]).unwrap(), b"x");
}

#[test]
fn encryption__cipher__test_decrypt_will_raise_an_activerecord_encryption_errors_decryption_error_when_none_of_the_keys_works(
) {
    let m = Cipher::encrypt(b"x", &k("b").secret, false).unwrap();
    let e = Cipher::decrypt(&m, &[&k("a").secret, &k("c").secret]).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Decryption);
}

#[test]
fn encryption__cipher__test_keep_encoding_from_the_source_string() {
    // Rust strings are UTF-8 end to end: bytes in, the same bytes out.
    let key = k("a");
    let m = Cipher::encrypt("ünï".as_bytes(), &key.secret, false).unwrap();
    assert_eq!(
        String::from_utf8(Cipher::decrypt(&m, &[&key.secret]).unwrap()).unwrap(),
        "ünï"
    );
}

#[test]
fn encryption__cipher__test_can_encode_unicode_strings_with_emojis() {
    let key = k("a");
    let text = "Getting around 🚀 and 🌍";
    let m = Cipher::encrypt(text.as_bytes(), &key.secret, false).unwrap();
    assert_eq!(
        Cipher::decrypt(&m, &[&key.secret]).unwrap(),
        text.as_bytes()
    );
}

#[test]
fn encryption__configurable__test_can_access_context_properties_with_top_level_getters() {
    // The top-level getter is `current()`; inside a scope it is the scope's context.
    assert_eq!(encryption_context::current().current_mode(), Mode::Normal);
    let seen = with_encryption_context_sync(EncryptionContext::new().mode(Mode::Null), || {
        encryption_context::current().current_mode()
    });
    assert_eq!(seen, Mode::Null);
    assert_eq!(encryption_context::current().current_mode(), Mode::Normal);
}

#[test]
fn encryption__configurable__test_configure_configures_initial_config_properties() {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": "the primary key",
        "deterministic_key": "the deterministic key",
        "key_derivation_salt": "the salt"
    }))
    .unwrap();
    assert!(matches!(&cfg.primary_key, OneOrMany::One(s) if s == "the primary key"));
    assert!(matches!(&cfg.deterministic_key, OneOrMany::One(s) if s == "the deterministic key"));
    assert_eq!(cfg.key_derivation_salt, "the salt");
    // `previous_schemes` are `Previous` entries on a scheme: they name the old encryptor.
    fn old() -> &'static Encryptor {
        static E: OnceLock<Encryptor> = OnceLock::new();
        E.get_or_init(|| {
            Encryptor::new(&cfg_of(serde_json::json!({"primary_key": "old"}))).unwrap()
        })
    }
    let prev = Previous {
        encryptor: old,
        deterministic: false,
        downcase: false,
    };
    assert!(std::ptr::eq((prev.encryptor)(), old()));
}

#[test]
fn encryption__encrypting_only_encryptor__test_decrypt_returns_the_passed_data() {
    let e = EncryptingOnly(ContentEncryptor::<Zlib>::new(true));
    assert_eq!(e.decrypt("Some text", &[]).unwrap(), b"Some text");
}

#[test]
fn encryption__encrypting_only_encryptor__test_encrypt_encrypts_the_passed_data() {
    let e = EncryptingOnly(ContentEncryptor::<Zlib>::new(true));
    assert_ne!(
        e.encrypt(b"Some text", &k("a"), false).unwrap(),
        "Some text"
    );
}

#[test]
fn encryption__encryptor__test_encrypt_and_decrypt_a_string() {
    let key = k("a");
    let t = TextEncryptor::encrypt(&enc(), b"my secret text", &key, false).unwrap();
    assert_eq!(
        TextEncryptor::decrypt(&enc(), &t, &[key]).unwrap(),
        b"my secret text"
    );
}

#[test]
fn encryption__encryptor__test_decrypt_an_invalid_string_will_raise_a_decryption_error() {
    let e = TextEncryptor::decrypt(&enc(), "some test that does not make sense", &[k("a")])
        .unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Decryption);
}

#[test]
fn encryption__encryptor__test_decrypt_an_encrypted_text_with_an_invalid_key_will_raise_a_decryption_error(
) {
    let t = TextEncryptor::encrypt(&enc(), b"x", &k("a"), false).unwrap();
    assert_eq!(
        TextEncryptor::decrypt(&enc(), &t, &[k("b")])
            .unwrap_err()
            .kind(),
        ErrorKind::Decryption
    );
}

#[test]
fn encryption__encryptor__test_if_an_encryption_error_happens_when_encrypting_an_encrypted_text_it_should_raise(
) {
    let e = TextEncryptor::encrypt(&enc(), b"x", &Key::new(vec![1; 5]), false).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Configuration);
}

#[test]
fn encryption__encryptor__test_content_is_compressed() {
    let long = "a".repeat(500);
    let m = enc()
        .encrypt_message(long.as_bytes(), &k("a"), false)
        .unwrap();
    assert!(m.headers.compressed());
    assert!(m.payload.unwrap().len() < long.len());
}

#[test]
fn encryption__encryptor__test_content_is_not_compressed_when_disabled() {
    let long = "a".repeat(500);
    let m = ContentEncryptor::<Zlib>::new(false)
        .encrypt_message(long.as_bytes(), &k("a"), false)
        .unwrap();
    assert!(!m.headers.compressed());
    assert_eq!(m.payload.unwrap().len(), long.len());
}

#[test]
fn encryption__encryptor__test_store_custom_metadata_with_the_encrypted_data_accessible_by_the_key_provider(
) {
    let mut key = k("a");
    key.public_tags.add("key", "baz").unwrap();
    let m = enc().encrypt_message(b"x", &key, false).unwrap();
    assert_eq!(m.headers.get("key"), Some(&Header::Str("baz".into())));
}

#[test]
fn encryption__encryptor__test_encrypted_returns_whether_the_passed_text_is_encrypted() {
    let t = TextEncryptor::encrypt(&enc(), b"x", &k("a"), false).unwrap();
    assert!(TextEncryptor::encrypted(&enc(), &t));
    assert!(!TextEncryptor::encrypted(&enc(), "x"));
}

#[test]
fn encryption__encryptor__test_decrypt_respects_encoding_even_when_compression_is_used() {
    let long = "é".repeat(300);
    let t = TextEncryptor::encrypt(&enc(), long.as_bytes(), &k("a"), false).unwrap();
    let back = TextEncryptor::decrypt(&enc(), &t, &[k("a")]).unwrap();
    assert_eq!(String::from_utf8(back).unwrap(), long);
}

#[test]
fn encryption__encryptor__test_accept_a_custom_compressor() {
    let e = ContentEncryptor::<Reverse>::new(true);
    let long = "abc".repeat(100);
    let m = e.encrypt_message(long.as_bytes(), &k("a"), false).unwrap();
    assert!(m.headers.compressed());
    assert_eq!(e.decrypt_message(&m, &[k("a")]).unwrap(), long.as_bytes());
}

#[test]
fn encryption__key_generator__test_generate_random_key_generates_random_keys_with_the_cipher_key_length_by_default(
) {
    assert_eq!(KeyGenerator::random_key(Cipher::KEY_LEN).len(), 32);
}

#[test]
fn encryption__key_generator__test_generate_random_key_generates_random_keys_with_a_custom_length()
{
    assert_eq!(KeyGenerator::random_key(8).len(), 8);
    assert_ne!(KeyGenerator::random_key(8), KeyGenerator::random_key(8));
}

#[test]
fn encryption__key_generator__test_generate_random_hex_key_generates_random_hexadecimal_keys_with_the_cipher_key_length_by_default(
) {
    let h = KeyGenerator::random_hex_key(Cipher::KEY_LEN);
    assert_eq!(h.len(), 64);
    assert!(h.chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn encryption__key_generator__test_generate_random_hex_key_generates_random_hexadecimal_keys_with_a_custom_length(
) {
    assert_eq!(KeyGenerator::random_hex_key(5).len(), 10);
}

#[test]
fn encryption__key_generator__test_derive_keys_using_the_configured_digest_algorithm() {
    let a = KeyGenerator::new("s", Digest::Sha256).derive_key_from("p", 32);
    let c = KeyGenerator::new("s", Digest::Sha512).derive_key_from("p", 32);
    assert_ne!(a, c);
    assert_eq!(
        c,
        KeyGenerator::new("s", Digest::Sha512).derive_key_from("p", 32)
    );
}

#[test]
fn encryption__key_generator__test_derive_key_derives_a_key_with_from_the_provided_password_with_the_cipher_key_length_by_default(
) {
    assert_eq!(
        KeyGenerator::new("s", Digest::Sha256)
            .derive_key_from("p", Cipher::KEY_LEN)
            .len(),
        32
    );
}

#[test]
fn encryption__key_generator__test_derive_key_derives_a_key_with_a_custom_length() {
    assert_eq!(
        KeyGenerator::new("s", Digest::Sha256)
            .derive_key_from("p", 12)
            .len(),
        12
    );
}

#[test]
fn encryption__key__test_a_key_can_store_a_secret_and_public_tags() {
    let mut key = Key::new(b"secret".to_vec());
    key.public_tags.add("key", "baz").unwrap();
    assert_eq!(key.secret, b"secret");
    assert_eq!(key.public_tags.get("key"), Some(&Header::Str("baz".into())));
}

#[test]
fn encryption__key__test_derive_from_instantiates_a_key_with_its_secret_derived_from_the_passed_password(
) {
    let key = Key::derive_from("some password", "salt");
    assert_eq!(key.secret.len(), Cipher::KEY_LEN);
    assert_eq!(
        key.secret,
        KeyGenerator::new("salt", Digest::Sha256).derive_key_from("some password", 32)
    );
}

#[test]
fn encryption__message_pack_message_serializer__test_serializes_messages() {
    assert_eq!(
        MessagePackSerializer::load(&MessagePackSerializer::dump(&sample())).unwrap(),
        sample()
    );
}

#[test]
fn encryption__message_pack_message_serializer__test_serializes_messages_with_nested_messages_in_their_headers(
) {
    let m = nested();
    assert_eq!(
        MessagePackSerializer::load(&MessagePackSerializer::dump(&m)).unwrap(),
        m
    );
}

#[test]
fn encryption__message_pack_message_serializer__test_detects_random_data_and_raises_a_decryption_error(
) {
    for bad in [&b"not msgpack"[..], &[0xc1][..], &[], &[0x92, 1][..]] {
        assert_eq!(
            MessagePackSerializer::load(bad).unwrap_err().kind(),
            ErrorKind::Decryption,
            "{bad:?}"
        );
    }
}

#[test]
fn encryption__message_pack_message_serializer__test_detects_random_json_hashes_and_raises_a_decryption_error(
) {
    for bad in [
        br#"{"some":"hash"}"#.as_slice(),
        br#"{"p":"YQ==","h":{}}"#.as_slice(),
    ] {
        assert_eq!(
            MessagePackSerializer::load(bad).unwrap_err().kind(),
            ErrorKind::Decryption
        );
    }
}

#[test]
fn encryption__message_pack_message_serializer__test_raises_a_typeerror_when_trying_to_deserialize_other_data_types(
) {
    // `load` takes bytes, so "another data type" arrives as a well-formed MessagePack value of
    // the wrong shape (an integer, a string, an array): a Decryption error, never a panic.
    for bad in [
        &[0x2a][..],
        &[0xa1, b'a'][..],
        &[0x91, 0x01][..],
        &[0xc0][..],
    ] {
        assert_eq!(
            MessagePackSerializer::load(bad).unwrap_err().kind(),
            ErrorKind::Decryption,
            "{bad:?}"
        );
    }
}

#[test]
fn encryption__message_pack_message_serializer__test_raises_decryption_when_trying_to_parse_message_with_more_than_one_nested_message(
) {
    let mut inner = Message::new(Some(b"in".to_vec()));
    inner
        .add_header(
            "b",
            Header::Message(Box::new(Message::new(Some(b"deep".to_vec())))),
        )
        .unwrap();
    let mut outer = Message::new(Some(b"out".to_vec()));
    outer
        .add_header("a", Header::Message(Box::new(inner)))
        .unwrap();
    let e = MessagePackSerializer::load(&MessagePackSerializer::dump(&outer)).unwrap_err();
    assert_eq!(e.kind(), ErrorKind::Decryption);
}

#[test]
fn encryption__message_serializer__test_serializes_messages() {
    let text = JsonSerializer::dump(&sample());
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert!(json["p"].is_string());
    assert_eq!(json["h"]["note"], "text");
    assert_eq!(JsonSerializer::load(&text).unwrap(), sample());
}

#[test]
fn encryption__message_serializer__test_serializes_messages_with_nested_messages_in_their_headers()
{
    let m = nested();
    assert_eq!(JsonSerializer::load(&JsonSerializer::dump(&m)).unwrap(), m);
}

#[test]
fn encryption__message_serializer__test_won_t_load_classes_from_json() {
    for text in [
        r#"{"json_class":"Object"}"#,
        r#"{"p":"YQ==","h":{"x":{"json_class":"Object"}}}"#,
    ] {
        assert_eq!(
            JsonSerializer::load(text).unwrap_err().kind(),
            ErrorKind::Decryption,
            "{text}"
        );
    }
}

#[test]
fn encryption__message_serializer__test_detects_random_json_data_and_raises_a_decryption_error() {
    for text in ["\"just a string\"", "42", "true", "null", "[1,2,3]"] {
        assert_eq!(
            JsonSerializer::load(text).unwrap_err().kind(),
            ErrorKind::Decryption,
            "{text:?}"
        );
    }
    // Rails `JSON::ParserError` -> `Errors::Encoding`; the encryptor turns it into Decryption.
    for text in ["not json at all", ""] {
        assert_eq!(
            JsonSerializer::load(text).unwrap_err().kind(),
            ErrorKind::Encoding,
            "{text:?}"
        );
    }
}

#[test]
fn encryption__message_serializer__test_detects_random_json_hashes_and_raises_a_decryption_error() {
    for text in [r#"{"some":"hash"}"#, r#"{"a":1,"b":[2]}"#, "{}"] {
        assert_eq!(
            JsonSerializer::load(text).unwrap_err().kind(),
            ErrorKind::Decryption,
            "{text}"
        );
    }
}

#[test]
fn encryption__message_serializer__test_detects_json_hashes_with_a_p_key_that_is_not_encoded_in_base64(
) {
    assert_eq!(
        JsonSerializer::load(r#"{"p":"not base64!","h":{}}"#)
            .unwrap_err()
            .kind(),
        ErrorKind::Encoding
    );
    assert_eq!(
        JsonSerializer::load(r#"{"p":"YQ==","h":{"iv":"***"}}"#)
            .unwrap_err()
            .kind(),
        ErrorKind::Encoding
    );
}

#[test]
fn encryption__message_serializer__test_raises_a_typeerror_when_trying_to_deserialize_other_data_types(
) {
    // `load` takes `&str`; wrongly typed JSON values are the reachable analogue.
    for text in [
        r#"{"p":5}"#,
        r#"{"p":["a"]}"#,
        r#"{"p":"YQ==","h":[1]}"#,
        r#"{"p":"YQ==","h":{"x":[1]}}"#,
    ] {
        assert_eq!(
            JsonSerializer::load(text).unwrap_err().kind(),
            ErrorKind::Decryption,
            "{text}"
        );
    }
    // Rails' `ALLOWED_VALUE_CLASSES` has `Float` and `NilClass`.
    for (text, header) in [
        (r#"{"p":"YQ==","h":{"x":1.5}}"#, Header::Float(1.5)),
        (r#"{"p":"YQ==","h":{"x":null}}"#, Header::Null),
    ] {
        let message = JsonSerializer::load(text).unwrap();
        assert_eq!(message.headers.get("x"), Some(&header), "{text}");
    }
}

#[test]
fn encryption__message_serializer__test_raises_decryption_when_trying_to_parse_message_with_more_than_one_nested_message(
) {
    let deep = r#"{"p":"YQ==","h":{"a":{"p":"YQ==","h":{"b":{"p":"YQ=="}}}}}"#;
    assert_eq!(
        JsonSerializer::load(deep).unwrap_err().kind(),
        ErrorKind::Decryption
    );
}

#[test]
fn encryption__message__test_add_header_lets_you_add_headers() {
    let mut m = Message::new(Some(b"p".to_vec()));
    m.add_header("key", "value").unwrap();
    m.add_header("other", 3i64).unwrap();
    assert_eq!(m.headers.get("key"), Some(&Header::Str("value".into())));
    assert_eq!(m.headers.get("other"), Some(&Header::Int(3)));
}

#[test]
fn encryption__message__test_add_headers_lets_you_add_multiple_headers() {
    let mut extra = Properties::new();
    extra.add("a", "1").unwrap();
    extra.add("b", true).unwrap();
    let mut m = Message::new(None);
    m.add_headers(&extra).unwrap();
    assert_eq!(m.headers.len(), 2);
    assert_eq!(m.headers.get("b"), Some(&Header::Bool(true)));
}

#[test]
fn encryption__message__test_headers_can_t_be_overridden() {
    let mut m = Message::new(None);
    m.add_header("key", "value").unwrap();
    assert_eq!(
        m.add_header("key", "other").unwrap_err().kind(),
        ErrorKind::EncryptedContentIntegrity
    );
    let mut again = Properties::new();
    again.add("key", "x").unwrap();
    assert_eq!(
        m.add_headers(&again).unwrap_err().kind(),
        ErrorKind::EncryptedContentIntegrity
    );
    assert_eq!(m.headers.get("key"), Some(&Header::Str("value".into())));
}

#[test]
fn encryption__message__test_validates_that_payloads_are_either_nil_or_strings() {
    // The payload is `Option<Vec<u8>>`: nil or bytes are the only shapes, and both survive a round trip.
    for payload in [None, Some(b"text".to_vec()), Some(Vec::new())] {
        let mut m = Message::new(payload);
        m.add_header("h", "v").unwrap();
        assert_eq!(
            JsonSerializer::load(&JsonSerializer::dump(&m))
                .unwrap()
                .payload,
            m.payload
        );
    }
}

#[test]
fn encryption__null_encryptor__test_encrypt_returns_the_passed_data() {
    assert_eq!(
        NullEncryptor.encrypt(b"Some text", &k("a"), false).unwrap(),
        "Some text"
    );
}

#[test]
fn encryption__null_encryptor__test_decrypt_returns_the_passed_data() {
    assert_eq!(
        NullEncryptor.decrypt("Some text", &[]).unwrap(),
        b"Some text"
    );
}

#[test]
fn encryption__null_encryptor__test_encrypted_returns_false() {
    assert!(!NullEncryptor.encrypted("Some text"));
}

#[test]
fn encryption__properties__test_behaves_like_a_hash() {
    let mut p = Properties::new();
    assert!(p.is_empty());
    p.add("key", "value").unwrap();
    assert_eq!(p.get("key"), Some(&Header::Str("value".into())));
    assert!(p.contains("key") && !p.contains("missing"));
    assert_eq!(p.keys().collect::<Vec<_>>(), ["key"]);
    assert_eq!(p.len(), 1);
}

#[test]
fn encryption__properties__test_defines_custom_accessors_for_some_default_properties() {
    let mut p = Properties::new();
    assert!(p.iv().is_none() && p.auth_tag().is_none() && !p.compressed());
    p.add(IV, Header::Bytes(vec![1, 2])).unwrap();
    p.add(AUTH_TAG, Header::Bytes(vec![3])).unwrap();
    p.add(ENCRYPTED_DATA_KEY, Header::Bytes(vec![4])).unwrap();
    p.add(ENCRYPTED_DATA_KEY_ID, "key-id").unwrap();
    p.add(COMPRESSED, true).unwrap();
    assert_eq!(p.iv(), Some(&[1u8, 2][..]));
    assert_eq!(p.auth_tag(), Some(&[3u8][..]));
    assert_eq!(p.encrypted_data_key(), Some(&Header::Bytes(vec![4])));
    assert_eq!(p.encrypted_data_key_id(), Some("key-id"));
    assert!(p.compressed());
}

#[test]
fn encryption__properties__test_raises_encryptedcontentintegrity_when_trying_to_override_properties(
) {
    let mut p = Properties::new();
    p.add(IV, Header::Bytes(vec![1])).unwrap();
    assert_eq!(
        p.add(IV, Header::Bytes(vec![2])).unwrap_err().kind(),
        ErrorKind::EncryptedContentIntegrity
    );
    assert_eq!(p.iv(), Some(&[1u8][..]));
}

#[test]
fn encryption__properties__test_add_will_add_all_the_properties_passed() {
    let mut a = Properties::new();
    a.add("a", "1").unwrap();
    a.add("n", 2i64).unwrap();
    let mut c = Properties::new();
    c.add("c", false).unwrap();
    c.add_all(&a).unwrap();
    assert_eq!(c.len(), 3);
    assert_eq!(c.get("n"), Some(&Header::Int(2)));
    assert_eq!(
        c.add_all(&a).unwrap_err().kind(),
        ErrorKind::EncryptedContentIntegrity
    );
}

#[test]
fn encryption__read_only_null_encryptor__test_decrypt_returns_the_encrypted_message() {
    assert_eq!(
        ReadOnlyNull.decrypt("Some text", &[]).unwrap(),
        b"Some text"
    );
}

#[test]
fn encryption__read_only_null_encryptor__test_encrypt_raises_an_encryption() {
    assert_eq!(
        ReadOnlyNull
            .encrypt(b"x", &k("a"), false)
            .unwrap_err()
            .kind(),
        ErrorKind::Encryption
    );
}

#[test]
fn encryption__scheme__test_validates_config_options_when_using_encrypted_attributes() {
    assert!(
        serde_json::from_value::<EncryptionConfig>(serde_json::json!({"primary_key":"p"})).is_err()
    );
    assert!(Encryptor::new(&cfg_of(serde_json::json!({"primary_key": ""}))).is_err());
}

#[test]
fn encryption__scheme__test_should_create_a_encryptor_well_when_compressor_is_given() {
    let long = "a".repeat(600);
    let a = Encrypted::<Compressing>::ciphertext_for(&long).unwrap();
    let b = Encrypted::<Plain>::ciphertext_for(&long).unwrap();
    assert!(a.len() < b.len());
    assert_eq!(Encrypted::<Compressing>::decrypt_text(&a).unwrap(), long);
}

#[test]
fn encryption__scheme__test_should_create_a_encryptor_well_when_compress_is_false() {
    let long = "a".repeat(600);
    let b = Encrypted::<Plain>::ciphertext_for(&long).unwrap();
    assert!(b.len() > long.len());
    assert_eq!(Encrypted::<Plain>::decrypt_text(&b).unwrap(), long);
}
