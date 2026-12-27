//! Rails `activerecord/test/cases/encryption/{contexts,key_provider,derived_secret_key_provider,
//! deterministic_key_provider,envelope_encryption_key_provider}_test.rb`, one test per Rails test
//! (the function name is the Rails test name). Database rows run on SQLite, then on PostgreSQL when
//! `ORM_PG_URL` is set.
#![allow(
    non_snake_case,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::scratch;
use loco_orm::crypto::{
    Cipher, ErrorKind, Header, JsonSerializer, Key, Message, ENCRYPTED_DATA_KEY,
    ENCRYPTED_DATA_KEY_ID,
};
use loco_orm::encryption::EncryptedRecord;
use loco_orm::encryption_context::{
    current, protecting_encrypted_data, with_encryption_context, with_encryption_context_sync,
    without_encryption, without_encryption_sync, EncryptionContext, Mode,
};
use loco_orm::key_provider::{
    decrypt_with, encrypt_with, key_id, DerivedSecretKeyProvider, DeterministicKeyProvider,
    EnvelopeEncryptionKeyProvider, KeyProvider, StaticKeyProvider,
};
use loco_orm::msgpack::{BinaryScheme, EncryptedBinary};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

fn config() -> EncryptionConfig {
    serde_json::from_value(serde_json::json!({
        "primary_key": "primary-secret",
        "deterministic_key": "det-secret",
        "key_derivation_salt": "salt",
        "support_unencrypted_data": true,
    }))
    .unwrap()
}

static KEYS: OnceLock<Encryptor> = OnceLock::new();
fn keys() -> &'static Encryptor {
    KEYS.get_or_init(|| Encryptor::new(&config()).unwrap())
}

pub struct Plain;
impl Scheme for Plain {
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
pub struct DetScheme;
impl Scheme for DetScheme {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
pub struct Blob;
impl BinaryScheme for Blob {
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table_name = "er_providers_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<Encrypted<Plain>>,
    pub body: Option<Encrypted<Plain>>,
}
#[model(table_name = "er_providers_posts")]
pub struct PostDisk {
    pub id: Id<PostDisk>,
    pub title: Option<String>,
    pub body: Option<String>,
}
#[model(table_name = "er_providers_books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: Option<Encrypted<DetScheme>>,
}
#[model(table_name = "er_providers_pics")]
pub struct Pic {
    pub id: Id<Pic>,
    pub logo: Option<EncryptedBinary<Blob>>,
}
#[model(table_name = "er_providers_pics")]
pub struct PicDisk {
    pub id: Id<PicDisk>,
    pub logo: Option<Vec<u8>>,
}

async fn setup(db: &Db, pg: bool) {
    let (pk, blob) = if pg {
        ("BIGSERIAL PRIMARY KEY", "BYTEA")
    } else {
        ("INTEGER PRIMARY KEY", "BLOB")
    };
    for t in ["posts", "books", "pics"] {
        raw::execute(&format!("DROP TABLE IF EXISTS er_providers_{t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
    raw::execute(&format!(
        "CREATE TABLE er_providers_posts (id {pk}, title TEXT, body TEXT)"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    raw::execute(&format!(
        "CREATE TABLE er_providers_books (id {pk}, name TEXT)"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
    raw::execute(&format!(
        "CREATE TABLE er_providers_pics (id {pk}, logo {blob})"
    ))
    .run()
    .on(db)
    .await
    .unwrap();
}

static PG_LOCK: scratch::Serial = scratch::Serial::new("enc_rows_providers_PG_LOCK");

/// Run `body` on SQLite and, when `ORM_PG_URL` is set, on PostgreSQL.
macro_rules! on_both {
    ($body:ident) => {{
        let db = Db::connect("sqlite::memory:").await.unwrap();
        setup(&db, false).await;
        $body(&db).await;
        if let Ok(url) = crate::common::pg_test_url() {
            let _guard = PG_LOCK.lock().await;
            let db = Db::connect(&url).await.unwrap();
            setup(&db, true).await;
            $body(&db).await;
        } else {
            eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        }
    }};
}

/// The fixture of `contexts_test.rb`'s `setup`: one encrypted post.
async fn post(db: &Db) -> (Post, String) {
    let post = Post::new()
        .set(
            Post::title,
            Some(Encrypted::new("Some encrypted post title")),
        )
        .set(Post::body, Some(Encrypted::new("Some body")))
        .create()
        .on(db)
        .await
        .unwrap();
    let cipher = PostDisk::all()
        .on(db)
        .await
        .unwrap()
        .remove(0)
        .title
        .unwrap();
    assert!(Encrypted::<Plain>::encrypted(&cipher));
    (post, cipher)
}

fn title(p: &Post) -> &str {
    &p.title.as_ref().unwrap().0
}

// ---- contexts_test.rb --------------------------------------------------------------------------

async fn lets_override(db: &Db) {
    let (_, cipher) = post(db).await;
    Box::pin(with_encryption_context(
        EncryptionContext::new().mode(Mode::Null),
        async {
            let post = Post::all().on(db).await.unwrap().remove(0);
            assert_eq!(title(&post), cipher);
            post.change()
                .set(Post::title, Some(Encrypted::new("Some new title")))
                .update()
                .on(db)
                .await
                .unwrap();
        },
    ))
    .await;
    // `title_before_type_cast`: the stored text is the new title, unencrypted.
    let disk = PostDisk::all().on(db).await.unwrap().remove(0);
    assert_eq!(disk.title.as_deref(), Some("Some new title"));
}
#[tokio::test]
async fn encryption__contexts__test_with_encryption_context_lets_you_override_properties() {
    on_both!(lets_override);
}

async fn restores_on_error(db: &Db) {
    let (_, _) = post(db).await;
    let r = std::panic::catch_unwind(|| {
        with_encryption_context_sync(EncryptionContext::new().mode(Mode::Null), || {
            panic!("Some error")
        })
    });
    assert!(r.is_err());
    assert_eq!(current().current_mode(), Mode::Normal);
    let post = Post::all().on(db).await.unwrap().remove(0);
    assert_eq!(title(&post), "Some encrypted post title");
}
#[tokio::test]
async fn encryption__contexts__test_with_encryption_context_will_restore_previous_context_properties_when_there_is_an_error(
) {
    on_both!(restores_on_error);
}

#[test]
fn encryption__contexts__test_with_encryption_context_can_be_nested_multiple_times() {
    let mode = || current().current_mode();
    with_encryption_context_sync(EncryptionContext::new().mode(Mode::Null), || {
        assert_eq!(mode(), Mode::Null);
        with_encryption_context_sync(EncryptionContext::new().mode(Mode::Protected), || {
            assert_eq!(mode(), Mode::Protected);
            with_encryption_context_sync(EncryptionContext::new().mode(Mode::Normal), || {
                assert_eq!(mode(), Mode::Normal);
            });
            assert_eq!(mode(), Mode::Protected);
        });
        assert_eq!(mode(), Mode::Null);
    });
    assert_eq!(mode(), Mode::Normal);
}

async fn without_wont(db: &Db) {
    let (_, cipher) = post(db).await;
    Box::pin(without_encryption(async {
        let post = Post::all().on(db).await.unwrap().remove(0);
        assert_eq!(title(&post), cipher);
        post.change()
            .set(Post::title, Some(Encrypted::new("Some new title")))
            .update()
            .on(db)
            .await
            .unwrap();
    }))
    .await;
    // assert_not_encrypted_attribute: stored as is, not an encrypted message.
    let stored = PostDisk::all()
        .on(db)
        .await
        .unwrap()
        .remove(0)
        .title
        .unwrap();
    assert_eq!(stored, "Some new title");
    assert!(!Encrypted::<Plain>::encrypted(&stored));
}
#[tokio::test]
async fn encryption__contexts__test_without_encryption_won_t_decrypt_or_encrypt_data_automatically()
{
    on_both!(without_wont);
}

async fn without_binary(db: &Db) {
    without_encryption(async {
        Book::new()
            .set(Book::name, Some(Encrypted::new("Dune")))
            .create()
            .on(db)
            .await
            .unwrap();
        // A binary column holding bytes that are not UTF-8.
        Pic::new()
            .set(
                Pic::logo,
                Some(EncryptedBinary::new(vec![0xff, 0x00, 0xfe])),
            )
            .create()
            .on(db)
            .await
            .unwrap();
    })
    .await;
    let disk = PicDisk::all().on(db).await.unwrap().remove(0);
    assert_eq!(disk.logo.unwrap(), vec![0xff, 0x00, 0xfe]);
}
#[tokio::test]
async fn encryption__contexts__test_without_encryption_doesn_t_raise_on_binary_encoded_data() {
    on_both!(without_binary);
}

async fn protecting_reads(db: &Db) {
    let (_, cipher) = post(db).await;
    protecting_encrypted_data(async {
        let post = Post::all().on(db).await.unwrap().remove(0);
        assert_eq!(title(&post), cipher);
    })
    .await;
}
#[tokio::test]
async fn encryption__contexts__test_protecting_encrypted_data_don_t_decrypt_attributes_automatically(
) {
    on_both!(protecting_reads);
}

async fn protecting_queries(db: &Db) {
    let book = Book::new()
        .set(Book::name, Some(Encrypted::new("Dune")))
        .create()
        .on(db)
        .await
        .unwrap();
    Box::pin(protecting_encrypted_data(async {
        let found = Book::filter(Book::name.eq(Encrypted::<DetScheme>::new("Dune")))
            .all()
            .on(db)
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, book.id);
    }))
    .await;
}
#[tokio::test]
async fn encryption__contexts__test_protecting_encrypted_data_allows_db_queries_on_deterministic_attributes(
) {
    on_both!(protecting_queries);
}

async fn protected_no_crypt(db: &Db) {
    let (post, _) = post(db).await;
    protecting_encrypted_data(async {
        let e = post.encrypt().on(db).await.unwrap_err();
        assert!(matches!(e, Error::Configuration(_)), "{e:?}");
        let e = post.decrypt().on(db).await.unwrap_err();
        assert!(matches!(e, Error::Configuration(_)), "{e:?}");
    })
    .await;
}
#[tokio::test]
async fn encryption__contexts__test_can_t_encrypt_or_decrypt_in_protected_mode() {
    on_both!(protected_no_crypt);
}

async fn protected_invalid(db: &Db) {
    let (post, cipher) = post(db).await;
    Box::pin(protecting_encrypted_data(async {
        let e = post
            .change()
            .set(Post::title, Some(Encrypted::new("Some new title")))
            .update()
            .on(db)
            .await
            .unwrap_err();
        assert!(matches!(e, Error::Validation(_)), "{e:?}");
    }))
    .await;
    // Nothing was written.
    assert_eq!(
        PostDisk::all()
            .on(db)
            .await
            .unwrap()
            .remove(0)
            .title
            .unwrap(),
        cipher
    );
    without_encryption_sync(|| ());
}
#[tokio::test]
async fn encryption__contexts__test_protecting_encrypted_data_will_raise_a_validation_error_when_modifying_encrypting_attributes(
) {
    on_both!(protected_invalid);
}

// ---- key providers -----------------------------------------------------------------------------

fn build_keys(n: usize) -> Vec<Key> {
    (1..=n)
        .map(|i| Key::derive_from(&format!("some secret {i}"), "salt"))
        .collect()
}
fn msg() -> Message {
    Message::new(Some(b"some secret".to_vec()))
}
/// `assert_encryptor_works_with`: a round trip through the provider.
fn works_with(provider: &dyn KeyProvider) {
    let c = keys().content();
    let stored = encrypt_with(c, provider, b"some message", false).unwrap();
    assert_eq!(decrypt_with(c, provider, &stored).unwrap(), b"some message");
}

#[test]
fn encryption__derived_secret_key_provider__test_will_derive_a_key_with_the_right_length_from_the_given_password(
) {
    let p = DerivedSecretKeyProvider::new(&["some password"], "salt");
    let key = p.encryption_key().unwrap();
    assert_eq!(p.decryption_keys(&msg()).unwrap(), vec![key.clone()]);
    assert_eq!(key.secret.len(), Cipher::KEY_LEN);
}
#[test]
fn encryption__derived_secret_key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_false(
) {
    works_with(&DerivedSecretKeyProvider::new(
        &["one", "two", "three"],
        "salt",
    ));
}
#[test]
fn encryption__derived_secret_key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_true(
) {
    works_with(
        &DerivedSecretKeyProvider::new(&["one", "two", "three"], "salt").store_key_references(true),
    );
}

#[test]
fn encryption__deterministic_key_provider__test_will_raise_a_configuration_error_when_trying_to_configure_multiple_keys(
) {
    let err = DeterministicKeyProvider::new(&["secret 1", "secret 2"], "salt")
        .err()
        .unwrap();
    assert_eq!(err.kind(), ErrorKind::Configuration);
}

#[test]
fn encryption__envelope_encryption_key_provider__test_encryption_key_returns_random_encryption_keys(
) {
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], "salt");
    let mut secrets: Vec<Vec<u8>> = (0..5).map(|_| p.encryption_key().unwrap().secret).collect();
    secrets.sort();
    secrets.dedup();
    assert_eq!(secrets.len(), 5);
}
#[test]
fn encryption__envelope_encryption_key_provider__test_generate_random_encryption_key_generates_keys_of_32_bytes(
) {
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], "salt");
    assert_eq!(p.encryption_key().unwrap().secret.len(), 32);
}
#[test]
fn encryption__envelope_encryption_key_provider__test_generated_random_keys_carry_their_secret_encrypted_with_the_primary_key(
) {
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], "salt");
    let key = p.encryption_key().unwrap();
    let Some(Header::Message(wrapped)) = key.public_tags.get(ENCRYPTED_DATA_KEY) else {
        panic!("no encrypted data key tag");
    };
    let primary = p.active_primary_key().unwrap();
    assert_eq!(
        Cipher::decrypt(wrapped, &[primary.secret.as_slice()]).unwrap(),
        key.secret
    );
}
#[test]
fn encryption__envelope_encryption_key_provider__test_decryption_key_for_returns_the_decryption_key_for_a_message_that_was_encrypted_with_a_generated_encryption_key(
) {
    let p = EnvelopeEncryptionKeyProvider::new(&["primary"], "salt");
    let key = p.encryption_key().unwrap();
    let c = keys().content();
    let stored = encrypt_with(
        c,
        &StaticKeyProvider::new(vec![key.clone()]),
        b"some message",
        false,
    )
    .unwrap();
    let message = JsonSerializer::load(&stored).unwrap();
    assert_eq!(p.decryption_keys(&message).unwrap()[0].secret, key.secret);
}
#[test]
fn encryption__envelope_encryption_key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_false(
) {
    works_with(&EnvelopeEncryptionKeyProvider::new(
        &["key 1", "key 2"],
        "salt",
    ));
}
#[test]
fn encryption__envelope_encryption_key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_true(
) {
    works_with(
        &EnvelopeEncryptionKeyProvider::new(&["key 1", "key 2"], "salt").store_key_references(true),
    );
}

#[test]
fn encryption__key_provider__test_serves_a_single_key_for_encrypting_and_decrypting() {
    let key = build_keys(3).remove(0);
    let p = StaticKeyProvider::new(vec![key.clone()]);
    assert_eq!(p.encryption_key().unwrap(), key);
    assert_eq!(p.decryption_keys(&msg()).unwrap(), vec![key]);
}
#[test]
fn encryption__key_provider__test_serves_the_last_key_for_encrypting() {
    let ks = build_keys(3);
    let p = StaticKeyProvider::new(ks.clone());
    assert_eq!(p.encryption_key().unwrap(), ks[2]);
}
#[test]
fn encryption__key_provider__test_when_store_key_references_is_false_the_encryption_key_contains_a_reference_to_the_key_itself(
) {
    let p = StaticKeyProvider::new(build_keys(3));
    assert_eq!(
        p.encryption_key()
            .unwrap()
            .public_tags
            .encrypted_data_key_id(),
        None
    );
}
#[test]
fn encryption__key_provider__test_when_store_key_references_is_true_the_encryption_key_contains_a_reference_to_the_key_itself(
) {
    let ks = build_keys(3);
    let p = StaticKeyProvider::new(ks.clone()).store_key_references(true);
    assert_eq!(
        p.encryption_key()
            .unwrap()
            .public_tags
            .encrypted_data_key_id(),
        Some(key_id(&ks[2]).as_str())
    );
}
#[test]
fn encryption__key_provider__test_when_the_message_does_not_contain_any_key_reference_it_returns_all_the_keys(
) {
    let ks = build_keys(3);
    let p = StaticKeyProvider::new(ks.clone());
    assert_eq!(p.decryption_keys(&msg()).unwrap(), ks);
}
#[test]
fn encryption__key_provider__test_when_the_message_to_decrypt_contains_a_reference_to_the_key_id_it_will_return_an_array_only_with_that_message(
) {
    let ks = build_keys(3);
    let p = StaticKeyProvider::new(ks.clone());
    let mut m = msg();
    m.add_header(ENCRYPTED_DATA_KEY_ID, key_id(&ks[1]).as_str())
        .unwrap();
    assert_eq!(p.decryption_keys(&m).unwrap(), vec![ks[1].clone()]);
}
#[test]
fn encryption__key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_false(
) {
    works_with(&StaticKeyProvider::new(build_keys(3)).store_key_references(false));
}
#[test]
fn encryption__key_provider__test_work_with_multiple_keys_when_config_store_key_references_is_true()
{
    works_with(&StaticKeyProvider::new(build_keys(3)).store_key_references(true));
}
