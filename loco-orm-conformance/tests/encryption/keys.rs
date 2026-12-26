//! `key_test.rb`, `key_generator_test.rb`, `message_test.rb`, `properties_test.rb`.
use loco_orm::crypto::*;
use loco_orm_conformance::prelude::*;
use serde_json::json;

use super::common::*;

const EIC: &str = "ActiveRecord::Encryption::Errors::EncryptedContentIntegrity";

#[tokio::test]
async fn encryption__key__test_a_key_can_store_a_secret_and_public_tags() {
    let _cx = Cx::new(&[]).await;
    let mut key = Key::new(b"the secret".to_vec());
    key.public_tags.add("key", "the key reference").unwrap();
    check("L10", &String::from_utf8(key.secret.clone()).unwrap());
    check("L11", &text(key.public_tags.get("key")));
}

#[tokio::test]
async fn encryption__key__test_derive_from_instantiates_a_key_with_its_secret_derived_from_the_passed_password(
) {
    let _cx = Cx::new(&[]).await;
    check(
        "L15",
        &Key::derive_from_with("some password", SALT, Digest::Sha1).secret,
    );
}

#[tokio::test]
async fn encryption__key_generator__test_generate_random_key_generates_random_keys_with_the_cipher_key_length_by_default(
) {
    let _cx = Cx::new(&[]).await;
    let (a, b) = (
        KeyGenerator::random_key(Cipher::KEY_LEN),
        KeyGenerator::random_key(Cipher::KEY_LEN),
    );
    check_random_differs("L11", &hex(&a), &hex(&b));
    check("L12", &i64::try_from(a.len()).unwrap());
}

#[tokio::test]
async fn encryption__key_generator__test_generate_random_key_generates_random_keys_with_a_custom_length(
) {
    let _cx = Cx::new(&[]).await;
    let (a, b) = (KeyGenerator::random_key(10), KeyGenerator::random_key(10));
    check_random_differs("L16", &hex(&a), &hex(&b));
    check("L17", &i64::try_from(a.len()).unwrap());
}

#[tokio::test]
async fn encryption__key_generator__test_generate_random_hex_key_generates_random_hexadecimal_keys_with_the_cipher_key_length_by_default(
) {
    let _cx = Cx::new(&[]).await;
    let (a, b) = (
        KeyGenerator::random_hex_key(Cipher::KEY_LEN),
        KeyGenerator::random_hex_key(Cipher::KEY_LEN),
    );
    check_random_differs("L21", &a, &b);
    check("L22", &i64::try_from(a.len() / 2).unwrap());
}

#[tokio::test]
async fn encryption__key_generator__test_generate_random_hex_key_generates_random_hexadecimal_keys_with_a_custom_length(
) {
    let _cx = Cx::new(&[]).await;
    let (a, b) = (
        KeyGenerator::random_hex_key(10),
        KeyGenerator::random_hex_key(10),
    );
    check_random_differs("L26", &a, &b);
    check("L27", &i64::try_from(a.len() / 2).unwrap());
}

#[tokio::test]
async fn encryption__key_generator__test_derive_keys_using_the_configured_digest_algorithm() {
    let _cx = Cx::new(&[]).await;
    for (n, digest) in [Digest::Sha1, Digest::Sha256].into_iter().enumerate() {
        let derived = KeyGenerator::new(SALT, digest).derive_key_from("some secret", 20);
        check(&format!("L51#{n}"), &i64::try_from(derived.len()).unwrap());
        check(&format!("L53#{n}"), &derived);
    }
}

#[tokio::test]
async fn encryption__key_generator__test_derive_key_derives_a_key_with_from_the_provided_password_with_the_cipher_key_length_by_default(
) {
    let _cx = Cx::new(&[]).await;
    let g = generator();
    check("L36", &g.derive_key_from("some password", Cipher::KEY_LEN));
    check(
        "L37",
        &g.derive_key_from("some other password", Cipher::KEY_LEN),
    );
    check(
        "L38",
        &i64::try_from(g.derive_key_from("some password", Cipher::KEY_LEN).len()).unwrap(),
    );
}

#[tokio::test]
async fn encryption__key_generator__test_derive_key_derives_a_key_with_a_custom_length() {
    let _cx = Cx::new(&[]).await;
    let g = generator();
    check("L42", &g.derive_key_from("some password", 12));
    check("L43", &g.derive_key_from("some other password", 12));
    check(
        "L44",
        &i64::try_from(g.derive_key_from("some password", 12).len()).unwrap(),
    );
}

#[tokio::test]
async fn encryption__message__test_add_header_lets_you_add_headers() {
    let _cx = Cx::new(&[]).await;
    let mut m = Message::new(None);
    m.add_header("header_1", "value 1").unwrap();
    check("L10", &text(m.headers.get("header_1")));
}

#[tokio::test]
async fn encryption__message__test_add_headers_lets_you_add_multiple_headers() {
    let _cx = Cx::new(&[]).await;
    let mut extra = Properties::new();
    extra.add("header_1", "value 1").unwrap();
    extra.add("header_2", "value 2").unwrap();
    let mut m = Message::new(None);
    m.add_headers(&extra).unwrap();
    check("L16", &text(m.headers.get("header_1")));
    check("L17", &text(m.headers.get("header_2")));
}

#[tokio::test]
async fn encryption__message__test_headers_can_t_be_overridden() {
    let _cx = Cx::new(&[]).await;
    let mut once = Properties::new();
    once.add("header_1", "value 1").unwrap();
    let mut m = Message::new(None);
    m.add_headers(&once).unwrap();
    raises("L24", EIC, m.add_headers(&once));
    raises("L28", EIC, m.add_headers(&once));
}

#[tokio::test]
async fn encryption__properties__test_behaves_like_a_hash() {
    let _cx = Cx::new(&[]).await;
    let mut p = Properties::new();
    p.add("key_1", "value 1").unwrap();
    p.add("key_2", "value 2").unwrap();
    check("L14", &text(p.get("key_1")));
    check("L15", &text(p.get("key_2")));
}

#[tokio::test]
async fn encryption__properties__test_defines_custom_accessors_for_some_default_properties() {
    let _cx = Cx::new(&[]).await;
    let mut p = Properties::new();
    p.add(AUTH_TAG, Header::Bytes(b"some auth tag".to_vec()))
        .unwrap();
    check(
        "L22",
        &p.auth_tag()
            .map(|b| String::from_utf8_lossy(b).into_owned()),
    );
    check("L23", &text(p.get("at")));
}

#[tokio::test]
async fn encryption__properties__test_raises_encryptedcontentintegrity_when_trying_to_override_properties(
) {
    let _cx = Cx::new(&[]).await;
    let mut p = Properties::new();
    p.add("key_1", "value 1").unwrap();
    raises("L29", EIC, p.add("key_1", "value 1"));
}

#[tokio::test]
async fn encryption__properties__test_add_will_add_all_the_properties_passed() {
    let _cx = Cx::new(&[]).await;
    let mut extra = Properties::new();
    extra.add("key_1", "value 1").unwrap();
    extra.add("key_2", "value 2").unwrap();
    let mut p = Properties::new();
    p.add_all(&extra).unwrap();
    check("L37", &text(p.get("key_1")));
    check("L38", &text(p.get("key_2")));
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .fold(String::new(), |all, x| all + &format!("{x:02x}"))
}
