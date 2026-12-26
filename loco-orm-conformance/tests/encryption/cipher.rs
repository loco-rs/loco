//! `cipher_test.rb`, `encryptor_test.rb`, `null_encryptor_test.rb`, `encrypting_only_encryptor_test.rb`,
//! `read_only_null_encryptor_test.rb`.
use loco_orm::crypto::*;
use loco_orm::key_provider::{decrypt_with, encrypt_with, DerivedSecretKeyProvider, KeyProvider};
use loco_orm_conformance::prelude::*;

use super::common::*;

const DECRYPTION: &str = "ActiveRecord::Encryption::Errors::Decryption";
const ENCRYPTION: &str = "ActiveRecord::Encryption::Errors::Encryption";

fn plain_key() -> Vec<u8> {
    KeyGenerator::random_key(Cipher::KEY_LEN)
}

#[tokio::test]
async fn encryption__cipher__test_encrypts_returns_a_encrypted_test_that_can_be_decrypted_with_the_same_key(
) {
    let _cx = Cx::new(&[]).await;
    let key = plain_key();
    let encrypted = Cipher::encrypt(b"clean text", &key, false).unwrap();
    check(
        "L13",
        &string(Cipher::decrypt(&encrypted, &[&key]).unwrap()),
    );
}

#[tokio::test]
async fn encryption__cipher__test_by_default_encrypts_uses_random_initialization_vectors_for_each_encryption_operation(
) {
    let _cx = Cx::new(&[]).await;
    let key = plain_key();
    let a = Cipher::encrypt(b"clean text", &key, false).unwrap();
    let b = Cipher::encrypt(b"clean text", &key, false).unwrap();
    check_held("L17", &["refute_equal"], a != b);
}

#[tokio::test]
async fn encryption__cipher__test_deterministic_encryption_with_deterministic_param() {
    let _cx = Cx::new(&[]).await;
    let key = plain_key();
    let a = Cipher::encrypt(b"clean text", &key, true).unwrap();
    let b = Cipher::encrypt(b"clean text", &key, true).unwrap();
    check_held("L21", &["assert_equal"], a.payload == b.payload);
}

#[tokio::test]
async fn encryption__cipher__test_raises_an_argumenterror_when_provided_a_key_with_the_wrong_length(
) {
    let _cx = Cx::new(&[]).await;
    raises(
        "L25",
        "ArgumentError",
        Cipher::encrypt(b"clean text", b"invalid key", false),
    );
}

#[tokio::test]
async fn encryption__cipher__test_iv_length_returns_the_iv_length_of_the_cipher() {
    let _cx = Cx::new(&[]).await;
    check("L31", &i64::try_from(Cipher::iv_length()).unwrap());
}

#[tokio::test]
async fn encryption__cipher__test_generates_different_ciphertexts_on_different_invocations_with_the_same_key_not_deterministic(
) {
    let _cx = Cx::new(&[]).await;
    let key = plain_key();
    let a = Cipher::encrypt(b"clean text", &key, false).unwrap();
    let b = Cipher::encrypt(b"clean text", &key, false).unwrap();
    check_held("L36", &["refute_equal"], a != b);
}

#[tokio::test]
async fn encryption__cipher__test_decrypt_can_work_with_multiple_keys() {
    let _cx = Cx::new(&[]).await;
    let key = plain_key();
    let encrypted = Cipher::encrypt(b"clean text", &key, false).unwrap();
    let wrong: &[u8] = b"some wrong key";
    let other: &[u8] = b"some other wrong key";
    check(
        "L42",
        &string(Cipher::decrypt(&encrypted, &[wrong, &key]).unwrap()),
    );
    check(
        "L43",
        &string(Cipher::decrypt(&encrypted, &[wrong, &key, other]).unwrap()),
    );
    check(
        "L44",
        &string(Cipher::decrypt(&encrypted, &[&key, wrong, other]).unwrap()),
    );
}

#[tokio::test]
#[allow(
    clippy::tuple_array_conversions,
    reason = "`a` and `b` are the two thread results, named separately above"
)]
async fn encryption__cipher__test_decrypt_will_raise_an_activerecord_encryption_errors_decryption_error_when_none_of_the_keys_works(
) {
    let _cx = Cx::new(&[]).await;
    let key = plain_key();
    let encrypted = Cipher::encrypt(b"clean text", &key, false).unwrap();
    let (a, b): (&[u8], &[u8]) = (b"some wrong key", b"other wrong key");
    raises("L50", DECRYPTION, Cipher::decrypt(&encrypted, &[a, b]));
}

#[tokio::test]
async fn encryption__cipher__test_keep_encoding_from_the_source_string() {
    let _cx = Cx::new(&[]).await;
    // Rust strings are UTF-8 and the cipher works on bytes: the bytes of an ISO-8859-1 text come back unchanged.
    let latin1: Vec<u8> = b"some string \xe9\xfc".to_vec();
    let key = plain_key();
    let encrypted = Cipher::encrypt(&latin1, &key, false).unwrap();
    check_held(
        "L58",
        &["assert_equal"],
        Cipher::decrypt(&encrypted, &[&key]).unwrap() == latin1,
    );
}

#[tokio::test]
async fn encryption__cipher__test_can_encode_unicode_strings_with_emojis() {
    let _cx = Cx::new(&[]).await;
    let key = plain_key();
    let encrypted = Cipher::encrypt(
        "Getting around with the \u{26a1}\u{fe0f}Go Menu".as_bytes(),
        &key,
        false,
    )
    .unwrap();
    check(
        "L63",
        &string(Cipher::decrypt(&encrypted, &[&key]).unwrap()),
    );
}

const fn enc() -> ContentEncryptor<Zlib> {
    ContentEncryptor::new(true)
}

/// `assert_encrypt_text` (`encryptor_test.rb:108`).
fn assert_encrypt_text(encryptor: &ContentEncryptor<Zlib>, clean: &str, text_is_random: bool) {
    let k = key("This is my secret 256 bits key!!");
    let encrypted = TextEncryptor::encrypt(encryptor, clean.as_bytes(), &k, false).unwrap();
    let decrypted = string(TextEncryptor::decrypt(encryptor, &encrypted, &[k]).unwrap());
    check_held("L110", &["refute_equal"], encrypted != clean);
    if text_is_random {
        check_held("L111", &["assert_equal"], decrypted == clean);
    } else {
        check("L111", &decrypted);
    }
}

#[tokio::test]
async fn encryption__encryptor__test_encrypt_and_decrypt_a_string() {
    let _cx = Cx::new(&[]).await;
    assert_encrypt_text(&enc(), "my secret text", false);
}

#[tokio::test]
async fn encryption__encryptor__test_decrypt_an_invalid_string_will_raise_a_decryption_error() {
    let _cx = Cx::new(&[]).await;
    raises(
        "L22",
        DECRYPTION,
        TextEncryptor::decrypt(&enc(), "some test that does not make sense", &[key("a")]),
    );
}

#[tokio::test]
async fn encryption__encryptor__test_decrypt_an_encrypted_text_with_an_invalid_key_will_raise_a_decryption_error(
) {
    let _cx = Cx::new(&[]).await;
    let encrypted =
        TextEncryptor::encrypt(&enc(), b"Some text to encrypt", &key("a"), false).unwrap();
    raises(
        "L28",
        DECRYPTION,
        decrypt_with(
            &enc(),
            &DerivedSecretKeyProvider::new(&["some invalid key"], SALT),
            &encrypted,
        ),
    );
}

#[tokio::test]
async fn encryption__encryptor__test_content_is_compressed() {
    let _cx = Cx::new(&[]).await;
    let content = KeyGenerator::random_hex_key(5 * 1024);
    let k = key("a");
    let cipher_text = TextEncryptor::encrypt(&enc(), content.as_bytes(), &k, false).unwrap();
    assert_encrypt_text(&enc(), &content, true);
    check("L48", &(cipher_text.len() < content.len()));
}

#[tokio::test]
async fn encryption__encryptor__test_content_is_not_compressed_when_disabled() {
    let _cx = Cx::new(&[]).await;
    let plain = ContentEncryptor::<Zlib>::new(false);
    let content = KeyGenerator::random_hex_key(5 * 1024);
    let k = key("a");
    let cipher_text = TextEncryptor::encrypt(&plain, content.as_bytes(), &k, false).unwrap();
    assert_encrypt_text(&plain, &content, true);
    check("L57", &(cipher_text.len() > content.len()));
}

/// `key_provider.stub :decryption_keys, ->(message) { [key] }`: the provider reads the tag the message carries.
struct ByTag(Key);
impl KeyProvider for ByTag {
    fn encryption_key(&self) -> Res<Key> {
        Ok(self.0.clone())
    }
    fn decryption_keys(&self, message: &Message) -> Res<Vec<Key>> {
        let known = message.headers.get("key") == self.0.public_tags.get("key");
        Ok(if known {
            vec![self.0.clone()]
        } else {
            Vec::new()
        })
    }
}

#[tokio::test]
async fn encryption__encryptor__test_store_custom_metadata_with_the_encrypted_data_accessible_by_the_key_provider(
) {
    let _cx = Cx::new(&[]).await;
    let mut k = Key::new(b"This is my secret 256 bits key!!".to_vec());
    k.public_tags.add("key", "my tag").unwrap();
    let provider = ByTag(k);
    let encrypted = encrypt_with(&enc(), &provider, b"some text", false).unwrap();
    check(
        "L74",
        &string(decrypt_with(&enc(), &provider, &encrypted).unwrap()),
    );
}

#[tokio::test]
async fn encryption__encryptor__test_encrypted_returns_whether_the_passed_text_is_encrypted() {
    let _cx = Cx::new(&[]).await;
    let encrypted = TextEncryptor::encrypt(&enc(), b"clean text", &key("a"), false).unwrap();
    check("L79", &TextEncryptor::encrypted(&enc(), &encrypted));
    check("L80", &TextEncryptor::encrypted(&enc(), "clean text"));
}

#[tokio::test]
async fn encryption__encryptor__test_decrypt_respects_encoding_even_when_compression_is_used() {
    let _cx = Cx::new(&[]).await;
    // The payload is bytes: an ISO-8859-1 text comes back byte for byte, compressed or not.
    let mut text = b"The Starfleet is here ".to_vec();
    text.extend("OMG! ".repeat(50).as_bytes());
    text.extend(b"!\xe9");
    let k = key("a");
    let encrypted = TextEncryptor::encrypt(&enc(), &text, &k, false).unwrap();
    check_held(
        "L88",
        &["assert_equal"],
        TextEncryptor::decrypt(&enc(), &encrypted, &[k]).unwrap() == text,
    );
}

#[tokio::test]
async fn encryption__null_encryptor__test_encrypt_returns_the_passed_data() {
    let _cx = Cx::new(&[]).await;
    check(
        "L11",
        &NullEncryptor
            .encrypt(b"Some data", &key("a"), false)
            .unwrap(),
    );
}

#[tokio::test]
async fn encryption__null_encryptor__test_decrypt_returns_the_passed_data() {
    let _cx = Cx::new(&[]).await;
    check(
        "L15",
        &string(NullEncryptor.decrypt("Some data", &[]).unwrap()),
    );
}

#[tokio::test]
async fn encryption__null_encryptor__test_encrypted_returns_false() {
    let _cx = Cx::new(&[]).await;
    check("L19", &NullEncryptor.encrypted("Some data"));
}

#[tokio::test]
async fn encryption__encrypting_only_encryptor__test_decrypt_returns_the_passed_data() {
    let _cx = Cx::new(&[]).await;
    let e = EncryptingOnly(ContentEncryptor::<Zlib>::new(true));
    check("L12", &string(e.decrypt("Some data", &[]).unwrap()));
}

#[tokio::test]
async fn encryption__encrypting_only_encryptor__test_encrypt_encrypts_the_passed_data() {
    let _cx = Cx::new(&[]).await;
    let e = EncryptingOnly(ContentEncryptor::<Zlib>::new(true));
    let k = key("a");
    let encrypted = e.encrypt(b"Some data", &k, false).unwrap();
    check_held("L17", &["refute_equal"], encrypted != "Some data");
    check(
        "L18",
        &string(TextEncryptor::decrypt(&enc(), &encrypted, &[k]).unwrap()),
    );
}

#[tokio::test]
async fn encryption__read_only_null_encryptor__test_decrypt_returns_the_encrypted_message() {
    let _cx = Cx::new(&[]).await;
    check(
        "L11",
        &string(ReadOnlyNull.decrypt("some text", &[]).unwrap()),
    );
}

#[tokio::test]
async fn encryption__read_only_null_encryptor__test_encrypt_raises_an_encryption() {
    let _cx = Cx::new(&[]).await;
    raises(
        "L15",
        ENCRYPTION,
        ReadOnlyNull.encrypt(b"x", &key("a"), false),
    );
}

// ---- aes256_gcm_test.rb (unit XN, D3304): `Cipher::Aes256Gcm` through `Cipher`. -------------------

/// `assert_cipher_encrypts(cipher, content)`: the encrypted message is not the clear text, and
/// decrypting it gives the clear text back (L47, L48).
fn cipher_encrypts(deterministic: bool, clear: &str) {
    let key = plain_key();
    let encrypted = Cipher::encrypt(clear.as_bytes(), &key, deterministic).unwrap();
    check_held(
        "L47",
        &["refute_equal"],
        // The message (payload and headers), not only its payload, is compared with the clear text.
        !(encrypted.headers.is_empty() && encrypted.payload.as_deref() == Some(clear.as_bytes())),
    );
    check(
        "L48",
        &string(Cipher::decrypt(&encrypted, &[&key]).unwrap()),
    );
}

#[tokio::test]
async fn encryption__cipher__aes256_gcm__test_encrypts_strings() {
    let _cx = Cx::new(&[]).await;
    cipher_encrypts(false, "Some clear text");
}

#[tokio::test]
async fn encryption__cipher__aes256_gcm__test_works_with_empty_strings() {
    let _cx = Cx::new(&[]).await;
    cipher_encrypts(false, "");
}

#[tokio::test]
async fn encryption__cipher__aes256_gcm__test_uses_non_deterministic_encryption_by_default() {
    let _cx = Cx::new(&[]).await;
    let key = plain_key();
    let a = Cipher::encrypt(b"Some text", &key, false).unwrap();
    let b = Cipher::encrypt(b"Some text", &key, false).unwrap();
    check_held("L20", &["refute_equal"], a.payload != b.payload);
}

#[tokio::test]
async fn encryption__cipher__aes256_gcm__test_in_deterministic_mode_it_generates_the_same_ciphertext_for_the_same_inputs(
) {
    let _cx = Cx::new(&[]).await;
    cipher_encrypts(true, "Some clear text");
    let key = plain_key();
    let a = Cipher::encrypt(b"Some text", &key, true).unwrap();
    let b = Cipher::encrypt(b"Some text", &key, true).unwrap();
    let other = Cipher::encrypt(b"Some other text", &key, true).unwrap();
    check_held("L28", &["assert_equal"], a.payload == b.payload);
    check_held("L29", &["refute_equal"], a.payload != other.payload);
}

#[tokio::test]
async fn encryption__cipher__aes256_gcm__test_it_generates_different_ivs_for_different_ciphertexts()
{
    let _cx = Cx::new(&[]).await;
    let key = plain_key();
    let a = Cipher::encrypt(b"Some text", &key, true).unwrap();
    let b = Cipher::encrypt(b"Some text", &key, true).unwrap();
    let other = Cipher::encrypt(b"Some other text", &key, true).unwrap();
    check_held("L35", &["assert_equal"], a.headers.iv() == b.headers.iv());
    check_held(
        "L36",
        &["refute_equal"],
        a.headers.iv() != other.headers.iv(),
    );
}
