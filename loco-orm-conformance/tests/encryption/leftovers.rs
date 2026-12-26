//! `encryptor_test.rb` (a failing provider, a custom compressor), `configurable_test.rb`, `scheme_test.rb`.
use loco_orm::crypto::*;
use loco_orm::encryption::{OneOrMany, Previous};
use loco_orm::encryption_context::{with_encryption_context_sync, EncryptionContext};
use loco_orm::key_provider::{
    decrypt_with, encrypt_with, DerivedSecretKeyProvider, DeterministicKeyProvider, KeyProvider,
};
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use loco_orm_conformance::prelude::*;
use std::any::TypeId;
use std::sync::OnceLock;

use super::common::*;
use super::models::Plain;

const ENCRYPTION: &str = "ActiveRecord::Encryption::Errors::Encryption";

/// `key_provider_that_raises_an_encryption_error` (`encryptor_test.rb:36)`: `encryption_key` raises `Errors::Encryption`.
struct Raising;
impl KeyProvider for Raising {
    fn encryption_key(&self) -> Res<Key> {
        Err(EncryptionError::of(ErrorKind::Encryption, "raised"))
    }
    fn decryption_keys(&self, _message: &Message) -> Res<Vec<Key>> {
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn encryption__encryptor__test_if_an_encryption_error_happens_when_encrypting_an_encrypted_text_it_should_raise(
) {
    let _cx = Cx::new(&[]).await;
    let content = ContentEncryptor::<Zlib>::new(true);
    raises(
        "L35",
        ENCRYPTION,
        encrypt_with(&content, &Raising, b"Some text to encrypt", false),
    );
}

/// `compressor` of `encryptor_test.rb:92`: `deflate` prefixes, `inflate` strips.
struct Prefixing;
impl Compressor for Prefixing {
    fn deflate(data: &[u8]) -> Vec<u8> {
        [b"deflated ".as_slice(), data].concat()
    }
    fn inflate(data: &[u8]) -> Res<Vec<u8>> {
        Ok(data.strip_prefix(b"deflated ").unwrap_or(data).to_vec())
    }
}

#[tokio::test]
async fn encryption__encryptor__test_accept_a_custom_compressor() {
    let _cx = Cx::new(&[]).await;
    let encryptor = ContentEncryptor::<Prefixing>::new(true);
    let clean = KeyGenerator::random_hex_key(5 * 1024);
    let k = key("This is my secret 256 bits key!!");
    let encrypted = TextEncryptor::encrypt(&encryptor, clean.as_bytes(), &k, false).unwrap();
    let decrypted = string(TextEncryptor::decrypt(&encryptor, &encrypted, &[k]).unwrap());
    check_held("L110", &["refute_equal"], encrypted != clean);
    check_held("L111", &["assert_equal"], decrypted == clean);
}

#[tokio::test]
async fn encryption__configurable__test_can_access_context_properties_with_top_level_getters() {
    let _cx = Cx::new(&[]).await;
    // `ActiveRecord::Encryption.key_provider` answers the context's. The context does not hand its provider out, so
    // each side is the provider at work: the configured one outside every scope, the scope's own inside.
    let content = ContentEncryptor::<Zlib>::new(true);
    let configured =
        DerivedSecretKeyProvider::with_digest(&["test master key"], SALT, Digest::Sha1);
    let own = DerivedSecretKeyProvider::new(&["another key"], SALT);
    let opens = |provider: &DerivedSecretKeyProvider, stored: &str| {
        decrypt_with(&content, provider, stored).is_ok_and(|clear| clear == b"text")
    };
    let write = || Encrypted::<Plain>::ciphertext_for("text").unwrap();
    let outside = write();
    let inside =
        with_encryption_context_sync(EncryptionContext::new().key_provider(own.clone()), write);
    check_held(
        "L9",
        &["assert_equal"],
        opens(&configured, &outside)
            && !opens(&own, &outside)
            && opens(&own, &inside)
            && !opens(&configured, &inside),
    );
}

/// `previous: [{ key_provider: DerivedSecretKeyProvider.new("some secret") }]`.
fn previous_key_provider() -> DerivedSecretKeyProvider {
    DerivedSecretKeyProvider::with_digest(&["some secret"], SALT, Digest::Sha1)
}
fn previous_scheme() -> &'static Encryptor {
    static E: OnceLock<Encryptor> = OnceLock::new();
    E.get_or_init(|| {
        let deterministic = DeterministicKeyProvider::new(&["unused"], SALT).unwrap();
        Encryptor::with_providers(previous_key_provider(), deterministic, false, true)
    })
}

fn configured() -> &'static Encryptor {
    static E: OnceLock<Encryptor> = OnceLock::new();
    E.get_or_init(|| Encryptor::new(&cfg()).unwrap())
}

fn cfg() -> EncryptionConfig {
    serde_json::from_value(serde_json::json!({
        "primary_key": "the primary key", "deterministic_key": "the deterministic key", "key_derivation_salt": "the salt"
    }))
    .unwrap()
}

struct WithPrevious;
impl Scheme for WithPrevious {
    fn previous() -> &'static [Previous] {
        &[Previous {
            encryptor: previous_scheme,
            deterministic: false,
            downcase: false,
        }]
    }
    fn encryptor() -> &'static Encryptor {
        configured()
    }
}

#[tokio::test]
async fn encryption__configurable__test_configure_configures_initial_config_properties() {
    let _cx = Cx::new(&[]).await;
    let config = cfg();
    let text = |m: &OneOrMany| match m {
        OneOrMany::One(s) => s.clone(),
        other @ OneOrMany::Many(_) => panic!("{other:?}"),
    };
    check("L23", &text(&config.primary_key));
    check("L24", &text(&config.deterministic_key));
    check("L25", &config.key_derivation_salt);
    // `config.previous_schemes.first.key_provider`: what that provider encrypted is read, by the only previous scheme.
    let content = ContentEncryptor::<Zlib>::new(true);
    let old = encrypt_with(&content, &previous_key_provider(), b"text", false).unwrap();
    check_held(
        "L26",
        &["assert_equal"],
        Encrypted::<WithPrevious>::previous_scheme_count() == 1
            && Encrypted::<WithPrevious>::decrypt_text(&old).is_ok_and(|clear| clear == "text")
            && configured().decrypt(&old, false).is_err(),
    );
}

struct Compressing;
impl Scheme for Compressing {
    fn encryptor() -> &'static Encryptor {
        static E: OnceLock<Encryptor> = OnceLock::new();
        E.get_or_init(|| {
            Encryptor::new(&cfg())
                .unwrap()
                .with_compressor::<Prefixing>(true)
        })
    }
}

struct NotCompressing;
impl Scheme for NotCompressing {
    fn encryptor() -> &'static Encryptor {
        static E: OnceLock<Encryptor> = OnceLock::new();
        E.get_or_init(|| {
            Encryptor::new(&cfg())
                .unwrap()
                .with_compressor::<Zlib>(false)
        })
    }
}

#[tokio::test]
async fn encryption__scheme__test_should_create_a_encryptor_well_when_compressor_is_given() {
    let _cx = Cx::new(&[]).await;
    let given = <Compressing as Scheme>::encryptor().compressor_id() == TypeId::of::<Prefixing>();
    let class = if given { "MyCompressor" } else { "another" };
    check(
        "L31",
        &serde_json::json!({ "__class": format!("ActiveRecord::Encryption::SchemeTest::{class}") }),
    );
}

#[tokio::test]
async fn encryption__scheme__test_should_create_a_encryptor_well_when_compress_is_false() {
    let _cx = Cx::new(&[]).await;
    check("L37", &<NotCompressing as Scheme>::encryptor().compress());
}

/// `example_of_valid_values` of `properties_test.rb` as far as a header can hold them: there is no
/// header for a float (`123.5`) or for `nil`.
fn valid_headers() -> Vec<Header> {
    vec![
        "a string".into(),
        123.into(),
        true.into(),
        false.into(),
        "a_symbol".into(),
        Header::Message(Box::new(Message::new(None))),
    ]
}

fn no_float_or_null_header() -> bool {
    use loco_orm_conformance::oracle::{known_gap, Dialect};
    known_gap(Dialect::Sqlite, "header-float-null")
        || known_gap(Dialect::Postgres, "header-float-null")
}

/// `Properties.new(some_value: value)` for each valid value. The forbidden class (L46) is the
/// compile-fail probe of the same name.
#[tokio::test]
async fn encryption__properties__test_validate_allowed_types_on_creation() {
    if no_float_or_null_header() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    for value in valid_headers() {
        Properties::new()
            .add("some_value", value)
            .expect("a valid header");
    }
}

/// `properties["some_value_0"] = value` for each valid value. The forbidden class (L56) is the
/// compile-fail probe of the same name.
#[tokio::test]
async fn encryption__properties__test_validate_allowed_types_setting_headers() {
    if no_float_or_null_header() {
        return;
    }
    let _cx = Cx::new(&[]).await;
    let mut properties = Properties::new();
    for (index, value) in valid_headers().into_iter().enumerate() {
        properties
            .add(&format!("some_value_{index}"), value)
            .expect("a valid header");
    }
}
