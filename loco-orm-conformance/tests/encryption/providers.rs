//! `key_provider_test.rb`, `derived_secret_key_provider_test.rb`, `deterministic_key_provider_test.rb`,
//! `envelope_encryption_key_provider_test.rb`.
use loco_orm::crypto::*;
use loco_orm::key_provider::*;
use loco_orm_conformance::prelude::*;

use super::common::*;

const CONFIGURATION: &str = "ActiveRecord::Encryption::Errors::Configuration";

/// A key as the recorder writes it: the secret in hex, and the tags (none here, so any tag is a mismatch).
fn key_json(key: &Key) -> serde_json::Value {
    let untagged = key.public_tags == Properties::default();
    let secret: String = key
        .secret
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let tags = untagged.then(|| serde_json::json!({}));
    serde_json::json!({ "secret": secret, "public_tags": tags })
}

fn keys_json(keys: &[Key]) -> Vec<serde_json::Value> {
    keys.iter().map(key_json).collect()
}

fn msg() -> Message {
    Message::new(Some(b"some secret".to_vec()))
}

/// `assert_encryptor_works_with` (`encryption/helper.rb`): `"some text"` encrypted and decrypted with the provider.
fn works_with(key: &str, provider: &dyn KeyProvider) {
    let content = ContentEncryptor::<Zlib>::new(true);
    let stored = encrypt_with(&content, provider, b"some text", false).unwrap();
    check(
        key,
        &string(decrypt_with(&content, provider, &stored).unwrap()),
    );
}

#[tokio::test]
async fn encryption__key_provider__test_serves_a_single_key_for_encrypting_and_decrypting() {
    let _cx = Cx::new(&[]).await;
    let key = build_keys(3).remove(0);
    let p = StaticKeyProvider::new(vec![key.clone()]);
    check("L16", &key_json(&p.encryption_key().unwrap()));
    check("L17", &keys_json(&p.decryption_keys(&msg()).unwrap()));
}

#[tokio::test]
async fn encryption__key_provider__test_serves_the_last_key_for_encrypting() {
    let _cx = Cx::new(&[]).await;
    let keys = build_keys(3);
    let p = StaticKeyProvider::new(keys.clone());
    check("L21", &key_json(&p.encryption_key().unwrap()));
}

#[tokio::test]
async fn encryption__key_provider__test_when_store_key_references_is_false_the_encryption_key_contains_a_reference_to_the_key_itself(
) {
    let _cx = Cx::new(&[]).await;
    let p = StaticKeyProvider::new(build_keys(3));
    check(
        "L25",
        &p.encryption_key()
            .unwrap()
            .public_tags
            .encrypted_data_key_id()
            .map(str::to_owned),
    );
}

#[tokio::test]
async fn encryption__key_provider__test_when_store_key_references_is_true_the_encryption_key_contains_a_reference_to_the_key_itself(
) {
    let _cx = Cx::new(&[]).await;
    let p = StaticKeyProvider::new(build_keys(3)).store_key_references(true);
    check(
        "L31",
        &p.encryption_key()
            .unwrap()
            .public_tags
            .encrypted_data_key_id()
            .map(str::to_owned),
    );
}

#[tokio::test]
async fn encryption__key_provider__test_when_the_message_does_not_contain_any_key_reference_it_returns_all_the_keys(
) {
    let _cx = Cx::new(&[]).await;
    let keys = build_keys(3);
    let p = StaticKeyProvider::new(keys.clone());
    check("L35", &keys_json(&p.decryption_keys(&msg()).unwrap()));
}

#[tokio::test]
async fn encryption__key_provider__test_when_the_message_to_decrypt_contains_a_reference_to_the_key_id_it_will_return_an_array_only_with_that_message(
) {
    let _cx = Cx::new(&[]).await;
    let keys = build_keys(3);
    let p = StaticKeyProvider::new(keys.clone());
    let mut m = msg();
    m.add_header(ENCRYPTED_DATA_KEY_ID, key_id(&keys[1]).as_str())
        .unwrap();
    check("L43", &keys_json(&p.decryption_keys(&m).unwrap()));
}

#[tokio::test]
async fn encryption__key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_false(
) {
    let _cx = Cx::new(&[]).await;
    works_with(
        "L49",
        &StaticKeyProvider::new(build_keys(3)).store_key_references(false),
    );
}

#[tokio::test]
async fn encryption__key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_true(
) {
    let _cx = Cx::new(&[]).await;
    works_with(
        "L55",
        &StaticKeyProvider::new(build_keys(3)).store_key_references(true),
    );
}

#[tokio::test]
async fn encryption__derived_secret_key_provider__test_will_derive_a_key_with_the_right_length_from_the_given_password(
) {
    let _cx = Cx::new(&[]).await;
    let p = DerivedSecretKeyProvider::new(&["some password"], SALT);
    let key = p.encryption_key().unwrap();
    check_held(
        "L16",
        &["assert_equal"],
        p.decryption_keys(&msg()).unwrap() == vec![key.clone()],
    );
    check("L17", &i64::try_from(key.secret.len()).unwrap());
}

#[tokio::test]
async fn encryption__derived_secret_key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_false(
) {
    let _cx = Cx::new(&[]).await;
    works_with(
        "L23",
        &StaticKeyProvider::new(build_keys(3)).store_key_references(false),
    );
}

#[tokio::test]
async fn encryption__derived_secret_key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_true(
) {
    let _cx = Cx::new(&[]).await;
    works_with(
        "L29",
        &StaticKeyProvider::new(build_keys(3)).store_key_references(true),
    );
}

#[tokio::test]
async fn encryption__deterministic_key_provider__test_will_raise_a_configuration_error_when_trying_to_configure_multiple_keys(
) {
    let _cx = Cx::new(&[]).await;
    raises(
        "L7",
        CONFIGURATION,
        DeterministicKeyProvider::new(&["secret 1", "secret 2"], SALT).map(|_| ()),
    );
}

#[tokio::test]
async fn encryption__envelope_encryption_key_provider__test_encryption_key_returns_random_encryption_keys(
) {
    let _cx = Cx::new(&[]).await;
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], SALT);
    let mut secrets: Vec<Vec<u8>> = (0..5).map(|_| p.encryption_key().unwrap().secret).collect();
    secrets.sort();
    secrets.dedup();
    check("L12", &i64::try_from(secrets.len()).unwrap());
}

#[tokio::test]
async fn encryption__envelope_encryption_key_provider__test_generate_random_encryption_key_generates_keys_of_32_bytes(
) {
    let _cx = Cx::new(&[]).await;
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], SALT);
    check(
        "L16",
        &i64::try_from(p.encryption_key().unwrap().secret.len()).unwrap(),
    );
}

#[tokio::test]
async fn encryption__envelope_encryption_key_provider__test_generated_random_keys_carry_their_secret_encrypted_with_the_primary_key(
) {
    let _cx = Cx::new(&[]).await;
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], SALT);
    let key = p.encryption_key().unwrap();
    let Some(Header::Message(wrapped)) = key.public_tags.get(ENCRYPTED_DATA_KEY) else {
        panic!("no encrypted data key tag");
    };
    let primary = p.active_primary_key().unwrap();
    let decrypted = Cipher::decrypt(wrapped, &[primary.secret.as_slice()]).unwrap();
    check_held("L22", &["assert_equal"], decrypted == key.secret);
}

#[tokio::test]
async fn encryption__envelope_encryption_key_provider__test_decryption_key_for_returns_the_decryption_key_for_a_message_that_was_encrypted_with_a_generated_encryption_key(
) {
    let _cx = Cx::new(&[]).await;
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], SALT);
    let key = p.encryption_key().unwrap();
    let content = ContentEncryptor::<Zlib>::new(true);
    let stored = encrypt_with(
        &content,
        &StaticKeyProvider::new(vec![key.clone()]),
        b"some message",
        false,
    )
    .unwrap();
    let message = JsonSerializer::load(&stored).unwrap();
    check_held(
        "L29",
        &["assert_equal"],
        p.decryption_keys(&message).unwrap()[0].secret == key.secret,
    );
}

#[tokio::test]
async fn encryption__envelope_encryption_key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_false(
) {
    let _cx = Cx::new(&[]).await;
    works_with(
        "L35",
        &EnvelopeEncryptionKeyProvider::new(&["key 1", "key 2"], SALT),
    );
}

#[tokio::test]
async fn encryption__envelope_encryption_key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_true(
) {
    let _cx = Cx::new(&[]).await;
    works_with(
        "L42",
        &EnvelopeEncryptionKeyProvider::new(&["key 1", "key 2"], SALT).store_key_references(true),
    );
}
