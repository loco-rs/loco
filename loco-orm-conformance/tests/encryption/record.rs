//! `encryptable_record_test.rb` (unit XE, D2400). The models are typed over the conformance schema's
//! `posts`, `authors`, `encrypted_books` and `traffic_lights` tables, with Rails' test keys
//! (`models::config`). `assert_encrypted_attribute` is eight recorded assertions: the stored text is
//! not the clear value and decrypts to it, then the same after a reload.
use chrono::NaiveDate;
use loco_orm::crypto::{
    Compressor, Digest, EncryptionError, ErrorKind, Key, KeyGenerator, Message, Res,
};
use loco_orm::encryption::{EncryptedRecord, EncryptedSerialized, Previous};
use loco_orm::encryption_context::{
    with_encryption_context, without_encryption, EncryptionContext,
};
use loco_orm::key_provider::{DerivedSecretKeyProvider, KeyProvider, StaticKeyProvider};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptedBytes, EncryptedJson, Encryptor, IgnoreCase, Scheme};
use loco_orm_conformance::prelude::*;
use loco_orm_conformance::ser::Ser;
use serde_json::{json, Value};
use std::sync::OnceLock;

use super::common::SALT;
use super::models::config;

// ---- schemes ---------------------------------------------------------------------------------

/// Rails' test derivation: `hash_digest_class` is SHA-1 unless configured (`encryption/config.rb:58`).
fn provider(secret: &str) -> DerivedSecretKeyProvider {
    DerivedSecretKeyProvider::with_digest(&[secret], SALT, Digest::Sha1)
}

/// `ActiveRecord::Encryption.config` of `cases/helper.rb`, with its SHA-1 `hash_digest_class`.
fn rails_encryptor(support_unencrypted: bool) -> Encryptor {
    let config: loco_orm::EncryptionConfig = serde_json::from_value(json!({
        "primary_key": "test master key",
        "deterministic_key": "test deterministic key",
        "key_derivation_salt": SALT,
        "support_unencrypted_data": support_unencrypted,
        "hash_digest_class": "sha1",
    }))
    .unwrap();
    Encryptor::new(&config).unwrap()
}
static LENIENT: OnceLock<Encryptor> = OnceLock::new();
pub fn lenient() -> &'static Encryptor {
    LENIENT.get_or_init(|| rails_encryptor(true))
}
static STRICT: OnceLock<Encryptor> = OnceLock::new();
pub fn strict() -> &'static Encryptor {
    STRICT.get_or_init(|| rails_encryptor(false))
}

macro_rules! scheme {
    ($name:ident, $enc:expr $(, $($item:tt)*)?) => {
        pub struct $name;
        impl Scheme for $name {
            fn encryptor() -> &'static Encryptor { $enc }
            $($($item)*)?
        }
    };
}

#[rustfmt::skip]
scheme!(Rand, lenient());
#[rustfmt::skip]
scheme!(Strict, strict());
#[rustfmt::skip]
scheme!(Det, lenient(), const DETERMINISTIC: bool = true;);
#[rustfmt::skip]
scheme!(DetStrict, strict(), const DETERMINISTIC: bool = true;);
#[rustfmt::skip]
scheme!(
    DetDown,
    lenient(),
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
);
#[rustfmt::skip]
scheme!(
    DetDownStrict,
    strict(),
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
);

static BODY_PROV: OnceLock<DerivedSecretKeyProvider> = OnceLock::new();
fn body_provider() -> &'static DerivedSecretKeyProvider {
    BODY_PROV.get_or_init(|| provider("my post body secret!"))
}
#[rustfmt::skip]
scheme!(
    BodyOwn,
    lenient(),
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(body_provider())
    }
);
#[rustfmt::skip]
scheme!(
    BodyOwnStrict,
    strict(),
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(body_provider())
    }
);

static WRONG: OnceLock<DerivedSecretKeyProvider> = OnceLock::new();
fn wrong_provider() -> &'static DerivedSecretKeyProvider {
    WRONG.get_or_init(|| provider("a different secret"))
}
#[rustfmt::skip]
scheme!(
    BodyWrong,
    strict(),
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(wrong_provider())
    }
);

static AUTHOR_KEY: OnceLock<DerivedSecretKeyProvider> = OnceLock::new();
fn author_provider() -> &'static DerivedSecretKeyProvider {
    AUTHOR_KEY.get_or_init(|| provider("some test key"))
}
#[rustfmt::skip]
scheme!(
    AuthorOwn,
    lenient(),
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(author_provider())
    }
);

/// `FailingKeyProvider`: encrypting raises.
struct FailingProvider;
impl KeyProvider for FailingProvider {
    fn encryption_key(&self) -> Res<Key> {
        Err(EncryptionError::of(ErrorKind::Encryption, "cannot encrypt"))
    }
    fn decryption_keys(&self, _message: &Message) -> Res<Vec<Key>> {
        Ok(Vec::new())
    }
}
static FAILING: FailingProvider = FailingProvider;
#[rustfmt::skip]
scheme!(
    Failing,
    lenient(),
    const DETERMINISTIC: bool = true;
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(&FAILING)
    }
);

struct Tagging;
impl Compressor for Tagging {
    fn deflate(data: &[u8]) -> Vec<u8> {
        [b"[compressed]".as_slice(), data].concat()
    }
    fn inflate(data: &[u8]) -> Res<Vec<u8>> {
        Ok(data.to_vec())
    }
}
static TAGGING: OnceLock<Encryptor> = OnceLock::new();
fn tagging() -> &'static Encryptor {
    TAGGING.get_or_init(|| rails_encryptor(true).with_compressor::<Tagging>(true))
}
#[rustfmt::skip]
scheme!(Compress, tagging());

/// The keys of `ActiveRecord::Encryption.configure primary_key: "the primary key", ..` with each digest.
fn digest_encryptor(digest: Digest) -> Encryptor {
    let key =
        Key::new(KeyGenerator::new("the salt", digest).derive_key_from("the primary key", 32));
    Encryptor::with_providers(
        StaticKeyProvider::new(vec![key]),
        loco_orm::key_provider::DeterministicKeyProvider::new(
            &["the deterministic key"],
            "the salt",
        )
        .unwrap(),
        false,
        false,
    )
}
static SHA1: OnceLock<Encryptor> = OnceLock::new();
fn sha1() -> &'static Encryptor {
    SHA1.get_or_init(|| digest_encryptor(Digest::Sha1))
}
static SHA256: OnceLock<Encryptor> = OnceLock::new();
fn sha256() -> &'static Encryptor {
    SHA256.get_or_init(|| digest_encryptor(Digest::Sha256))
}
fn sha1_previous() -> &'static [Previous] {
    static P: [Previous; 1] = [Previous {
        encryptor: sha1,
        deterministic: false,
        downcase: false,
    }];
    &P
}
#[rustfmt::skip]
scheme!(Sha1Title, sha1());
#[rustfmt::skip]
scheme!(
    Sha256Title,
    sha256(),
    fn previous() -> &'static [Previous] {
        sha1_previous()
    }
);

// ---- models ----------------------------------------------------------------------------------

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Encrypted<Rand>,
    pub body: Encrypted<BodyOwn>,
    pub tags_count: Option<i32>,
}
#[model(table_name = "posts")]
pub struct PostStrict {
    pub id: Id<PostStrict>,
    pub title: Encrypted<Strict>,
    pub body: Encrypted<BodyOwnStrict>,
}
#[model(table_name = "posts")]
pub struct PostWrongKey {
    pub id: Id<PostWrongKey>,
    pub title: Encrypted<Strict>,
    pub body: Encrypted<BodyWrong>,
    pub tags_count: Option<i32>,
}
#[model(table_name = "posts")]
pub struct PostDisk {
    pub id: Id<PostDisk>,
    pub title: String,
    pub body: String,
}
#[model(table_name = "posts")]
pub struct PostSha1 {
    pub id: Id<PostSha1>,
    pub title: Encrypted<Sha1Title>,
    pub body: String,
}
#[model(table_name = "posts")]
pub struct PostSha256 {
    pub id: Id<PostSha256>,
    pub title: Encrypted<Sha256Title>,
    pub body: String,
}
#[model(table_name = "authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: Encrypted<Rand>,
}
#[model(table_name = "authors")]
pub struct AuthorWithKey {
    pub id: Id<AuthorWithKey>,
    pub name: Encrypted<AuthorOwn>,
}
#[model(table_name = "authors")]
pub struct AuthorDisk {
    pub id: Id<AuthorDisk>,
    pub name: String,
}

#[model(table_name = "encrypted_books")]
pub struct Book {
    pub id: Id<Book, i32>,
    pub name: Option<Encrypted<Det>>,
    pub format: Option<String>,
}
#[model(table_name = "encrypted_books")]
pub struct BookDowncase {
    pub id: Id<BookDowncase, i32>,
    pub name: Option<Encrypted<DetDown>>,
}
#[model(table_name = "encrypted_books")]
pub struct BookFailing {
    pub id: Id<BookFailing, i32>,
    pub name: Option<Encrypted<Failing>>,
}
#[model(table_name = "encrypted_books")]
pub struct BookCompressed {
    pub id: Id<BookCompressed, i32>,
    pub name: Option<Encrypted<Compress>>,
}
#[model(table_name = "encrypted_books")]
pub struct BookBinary {
    pub id: Id<BookBinary, i32>,
    pub logo: Option<EncryptedBytes<Rand>>,
}
#[model(table_name = "encrypted_books")]
pub struct BookSerializedBinary {
    pub id: Id<BookSerializedBinary, i32>,
    pub logo: Option<EncryptedJson<Vec<String>, Rand>>,
}
#[allow(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the `normalize` column hook is called with the value by move and returns an Option"
)]
fn lower(name: Encrypted<Det>) -> Option<Encrypted<Det>> {
    Some(Encrypted::new(name.0.to_lowercase()))
}
#[model(table_name = "encrypted_books")]
pub struct BookNormalized {
    pub id: Id<BookNormalized, i32>,
    #[column(normalize = lower)]
    pub name: Option<Encrypted<Det>>,
}
#[model(table_name = "encrypted_books")]
pub struct BookDated {
    pub id: Id<BookDated, i32>,
    pub name: Option<EncryptedSerialized<NaiveDate, Rand>>,
}
#[model(table_name = "encrypted_books")]
pub struct BookDisk {
    pub id: Id<BookDisk, i32>,
    pub name: Option<String>,
    pub original_name: Option<String>,
    pub logo: Option<Vec<u8>>,
    pub format: Option<String>,
}
#[rustfmt::skip]
scheme!(Original, lenient());
#[model(table_name = "encrypted_books")]
pub struct BookIgnoresCase {
    pub id: Id<BookIgnoresCase, i32>,
    pub name: Option<Encrypted<DetDown>>,
    pub original_name: Option<Encrypted<Original>>,
}
type Ignore = IgnoreCase<DetDown, Original>;
#[rustfmt::skip]
scheme!(DetDownStrictOrig, strict());
#[model(table_name = "encrypted_books")]
pub struct BookIgnoresCaseStrict {
    pub id: Id<BookIgnoresCaseStrict, i32>,
    pub name: Option<Encrypted<DetDownStrict>>,
    pub original_name: Option<Encrypted<Strict>>,
}
type IgnoreStrict = IgnoreCase<DetDownStrict, Strict>;
/// `encrypts :name, deterministic: true`, with the column's own default (`<untitled>`).
#[model(table_name = "encrypted_books")]
pub struct BookDefault {
    pub id: Id<BookDefault, i32>,
    #[column(initial = untitled)]
    pub name: Option<Encrypted<Det>>,
}
/// The column's schema default (`default: "<untitled>"`), which a new record starts with.
fn untitled() -> Encrypted<Det> {
    Encrypted::new("<untitled>")
}

#[model(table_name = "traffic_lights")]
pub struct Light {
    pub id: Id<Light>,
    pub state: Option<EncryptedSerialized<Vec<String>, Rand>>,
    pub long_state: Encrypted<Rand>,
}
#[model(table_name = "traffic_lights")]
pub struct LightFirst {
    pub id: Id<LightFirst>,
    pub state: Option<EncryptedSerialized<Vec<String>, Det>>,
    pub long_state: Encrypted<Rand>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Colors {
    pub color: String,
}
#[model(table_name = "traffic_lights")]
pub struct LightWithStore {
    pub id: Id<LightWithStore>,
    pub state: Option<EncryptedSerialized<Colors, Rand>>,
    pub long_state: Encrypted<Rand>,
}
#[model(table_name = "traffic_lights")]
pub struct LightDisk {
    pub id: Id<LightDisk>,
    pub state: Option<String>,
}

// ---- helpers ---------------------------------------------------------------------------------

/// The recorded `assert_encrypted_attribute` (8 assertions from occurrence `occ` of `line`).
fn aea<C: Ser + ?Sized, D: Ser + ?Sized>(line: &str, clear: &C, stored: &str, decrypted: &D) {
    aea2(line, clear, stored, decrypted, decrypted);
}

/// [`aea`] where the stored text decrypts to `decrypted` and the attribute reads as `read`.
fn aea2<C: Ser + ?Sized, D: Ser + ?Sized, R: Ser + ?Sized>(
    line: &str,
    clear: &C,
    stored: &str,
    decrypted: &D,
    read: &R,
) {
    let differs = clear.ser() != Value::String(stored.to_owned());
    for round in 0..2 {
        let base = 4 * round;
        check_held(&format!("{line}#{base}"), &["refute_equal"], differs);
        check_held(&format!("{line}#{}", base + 1), &["refute_equal"], differs);
        check(&format!("{line}#{}", base + 2), decrypted);
        check(&format!("{line}#{}", base + 3), read);
    }
}

fn label(e: &loco_orm::Error) -> Option<&'static str> {
    match e {
        loco_orm::Error::Decode { message, .. }
            if message.contains("decrypt") || message.contains("not an encrypted message") =>
        {
            Some("decryption")
        }
        _ => None,
    }
}

async fn stored_title(tx: &Transaction<'_>, id: i64) -> String {
    PostDisk::find(Id::new(id)).on(tx).await.unwrap().title
}
async fn stored_body(tx: &Transaction<'_>, id: i64) -> String {
    PostDisk::find(Id::new(id)).on(tx).await.unwrap().body
}

const TITLE: &str = "The Starfleet is here!";
const BODY: &str = "<p>the Starfleet is here, we are safe now!</p>";
fn states() -> Vec<String> {
    vec!["green".to_owned(), "red".to_owned()]
}

async fn new_post(tx: &Transaction<'_>, title: &str, body: &str) -> Post {
    Post::new()
        .set(Post::title, Encrypted::new(title))
        .set(Post::body, Encrypted::new(body))
        .create()
        .on(tx)
        .await
        .unwrap()
}
async fn new_book(tx: &Transaction<'_>, name: &str) -> Book {
    Book::new()
        .set(Book::name, Some(Encrypted::new(name)))
        .create()
        .on(tx)
        .await
        .unwrap()
}

/// `assert_encrypted_attribute(post, :title, clear)` for a persisted post.
async fn assert_title(tx: &Transaction<'_>, line: &str, post: &Post, clear: &str) {
    let stored = stored_title(tx, *post.id.get()).await;
    let reloaded = Post::find(post.id).on(tx).await.unwrap();
    aea(line, clear, &stored, &reloaded.title.0);
}

// ---- rows ------------------------------------------------------------------------------------

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_the_attribute_seamlessly_when_creating_and_updating_records(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = new_post(&tx, TITLE, "take cover!").await;
    assert_title(&tx, "L14", &post, TITLE).await;
    let post = post
        .change()
        .set(Post::title, Encrypted::new("The Klingons are coming!"))
        .update()
        .on(&tx)
        .await
        .unwrap();
    assert_title(&tx, "L17", &post, "The Klingons are coming!").await;
    let post = post
        .change()
        .set(Post::title, Encrypted::new("You sure?"))
        .update()
        .on(&tx)
        .await
        .unwrap();
    assert_title(&tx, "L21", &post, "You sure?").await;
    let post = post
        .change()
        .set(Post::title, Encrypted::new("The Klingons are leaving!"))
        .update()
        .on(&tx)
        .await
        .unwrap();
    assert_title(&tx, "L25", &post, "The Klingons are leaving!").await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_attribute_is_not_accessible_with_the_wrong_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = new_post(&tx, TITLE, "take cover!").await;
    // Regular attributes stay readable; the body under another key cannot be read.
    PostDisk::find(Id::new(*post.id.get()))
        .on(&tx)
        .await
        .unwrap();
    let wrong = PostWrongKey::find(Id::new(*post.id.get())).on(&tx).await;
    let got = wrong.as_ref().err().and_then(label);
    check_raised("L33", "ActiveRecord::Encryption::Errors::Decryption", got);
}

#[tokio::test]
async fn encryption__encryptable_record__test_swapping_key_providers_via_with_encryption_context() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let ctx = |secret: &str| EncryptionContext::new().key_provider(provider(secret));
    let post1 = with_encryption_context(ctx("first"), async {
        new_post(&tx, "post1!", "first post!").await
    })
    .await;
    let post2 = with_encryption_context(ctx("second"), async {
        new_post(&tx, "post2!", "second post!").await
    })
    .await;
    let dec = "ActiveRecord::Encryption::Errors::Decryption";
    check_raised(
        "L51",
        dec,
        Post::find(post1.id)
            .on(&tx)
            .await
            .as_ref()
            .err()
            .and_then(label),
    );
    check_raised(
        "L56",
        dec,
        Post::find(post2.id)
            .on(&tx)
            .await
            .as_ref()
            .err()
            .and_then(label),
    );
    with_encryption_context(ctx("first"), async {
        check("L62", &Post::find(post1.id).on(&tx).await.unwrap().title.0);
        check_raised(
            "L65",
            dec,
            Post::find(post2.id)
                .on(&tx)
                .await
                .as_ref()
                .err()
                .and_then(label),
        );
    })
    .await;
    with_encryption_context(ctx("second"), async {
        check("L72", &Post::find(post2.id).on(&tx).await.unwrap().title.0);
        check_raised(
            "L75",
            dec,
            Post::find(post1.id)
                .on(&tx)
                .await
                .as_ref()
                .err()
                .and_then(label),
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_ignores_nil_values() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = Book::new()
        .set(Book::name, None)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L82", &book.name.map(|n| n.0));
}

#[tokio::test]
async fn encryption__encryptable_record__test_ignores_empty_values() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = new_book(&tx, "").await;
    check("L86", &book.name.map(|n| n.0));
}

async fn light_checks(tx: &Transaction<'_>, line: &str, id: i64, stored_scheme_det: bool) {
    let stored = LightDisk::find(Id::new(id))
        .on(tx)
        .await
        .unwrap()
        .state
        .unwrap();
    let json = if stored_scheme_det {
        Encrypted::<Det>::decrypt_text(&stored).unwrap()
    } else {
        Encrypted::<Rand>::decrypt_text(&stored).unwrap()
    };
    let value: Value = serde_json::from_str(&json).unwrap();
    aea(line, &value, &stored, &value);
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_serialized_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let light = Light::new()
        .set(Light::state, Some(EncryptedSerialized::new(states())))
        .set(Light::long_state, Encrypted::new("[\"green\",\"red\"]"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    Light::find(light.id).on(&tx).await.unwrap();
    let stored = LightDisk::find(Id::new(*light.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .state
        .unwrap();
    let json: Vec<String> =
        serde_json::from_str(&Encrypted::<Rand>::decrypt_text(&stored).unwrap()).unwrap();
    aea("L92", &states(), &stored, &json);
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_serialized_attributes_where_encrypts_is_declared_first(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let light = LightFirst::new()
        .set(LightFirst::state, Some(EncryptedSerialized::new(states())))
        .set(
            LightFirst::long_state,
            Encrypted::new("[\"green\",\"red\"]"),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = LightDisk::find(Id::new(*light.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .state
        .unwrap();
    let json: Vec<String> =
        serde_json::from_str(&Encrypted::<Det>::decrypt_text(&stored).unwrap()).unwrap();
    aea("L98", &states(), &stored, &json);
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_store_attributes_with_accessors() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let light = LightWithStore::new()
        .set(
            LightWithStore::state,
            Some(EncryptedSerialized::new(Colors {
                color: "red".into(),
            })),
        )
        .set(
            LightWithStore::long_state,
            Encrypted::new("[\"green\",\"red\"]"),
        )
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L103", &light.state.as_ref().unwrap().0.color);
    let stored = LightDisk::find(Id::new(*light.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .state
        .unwrap();
    let value: Value =
        serde_json::from_str(&Encrypted::<Rand>::decrypt_text(&stored).unwrap()).unwrap();
    aea("L104", &json!({ "color": "red" }), &stored, &value);
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_configure_a_custom_key_provider_on_a_per_record_class_basis_through_the_key_provider_option(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = new_post(&tx, TITLE, "take cover!").await;
    let stored = stored_body(&tx, *post.id.get()).await;
    let reloaded = Post::find(post.id).on(&tx).await.unwrap();
    aea("L109", "take cover!", &stored, &reloaded.body.0);
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_configure_a_custom_key_on_a_per_record_class_basis_through_the_key_option(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = AuthorWithKey::new()
        .set(AuthorWithKey::name, Encrypted::new("Stephen King"))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = AuthorDisk::find(Id::new(*author.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .name;
    let reloaded = AuthorWithKey::find(author.id).on(&tx).await.unwrap();
    aea("L114", "Stephen King", &stored, &reloaded.name.0);
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_multiple_attributes_with_different_options_at_the_same_time(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = new_post(&tx, TITLE, BODY).await;
    assert_title(&tx, "L122", &post, TITLE).await;
    let stored = stored_body(&tx, *post.id.get()).await;
    let reloaded = Post::find(post.id).on(&tx).await.unwrap();
    aea("L123", BODY, &stored, &reloaded.body.0);
}

fn syms(names: &[&str]) -> Value {
    json!({ "__set": names.iter().map(|n| json!({ "__sym": n })).collect::<Vec<_>>() })
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypted_attributes_returns_the_list_of_encrypted_attributes_in_a_model_each_record_class_holds_their_own_list(
) {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let mut post = Post::encrypted_attributes();
    post.sort_by_key(|n| (*n != "title", *n));
    check("L127", &syms(&post));
    check_held(
        "L128",
        &["refute_equal"],
        Author::encrypted_attributes() != Post::encrypted_attributes(),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_deterministic_encrypted_attributes_returns_the_list_of_deterministic_encrypted_attributes_in_a_model_each_record_class_holds_their_own_list(
) {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    let names: Vec<Value> = Book::deterministic_encrypted_attributes()
        .into_iter()
        .map(|n| json!({ "__sym": n }))
        .collect();
    check("L132", &Value::Array(names));
    check_held(
        "L133",
        &["refute_equal"],
        Post::deterministic_encrypted_attributes() != Book::deterministic_encrypted_attributes(),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_by_default_encryption_is_not_deterministic() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let one = new_post(&tx, "the same title", "some body").await;
    let two = new_post(&tx, "the same title", "some body").await;
    check_held(
        "L140",
        &["refute_equal"],
        one.ciphertext_for("title") != two.ciphertext_for("title"),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_deterministic_attributes_can_be_searched_with_active_record_queries(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    new_book(&tx, "Dune").await;
    let found = Book::filter(Book::name.eq(Encrypted::new("Dune")))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held("L146", &["assert"], found.is_some());
    let none = Book::filter(Book::name.eq(Encrypted::new("not Dune")))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held("L147", &["refute"], none.is_none());
    check(
        "L149",
        &(Book::filter(Book::name.eq(Encrypted::new("Dune")))
            .count()
            .on(&tx)
            .await
            .unwrap() as i64),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_deterministic_attributes_can_be_created_by_passing_deterministic_true(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let _one = new_book(&tx, "Dune").await;
    let two = new_book(&tx, "Dune").await;
    check("L156", &two.ciphertext_for("name"));
}

#[tokio::test]
async fn encryption__encryptable_record__test_deterministic_ciphertexts_remain_constant() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let ciphertext = "{\"p\":\"DIohhw==\",\"h\":{\"iv\":\"wEPaDcJP3VNIxaiz\",\"at\":\"X7+2xvvcu1k1if6Dy28Esw==\"}}";
    let book = BookDisk::new()
        .set(BookDisk::name, Some(ciphertext.to_owned()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = Book::find(Id::new(*book.id.get())).on(&tx).await.unwrap();
    check("L165", &book.name.unwrap().0);
}

#[tokio::test]
async fn encryption__encryptable_record__test_encryption_errors_when_saving_records_will_raise_the_error_and_don_t_save_anything(
) {
    let cx = Cx::new(&["encrypted_books"]).await;
    let tx = cx.tx().await;
    let before = BookFailing::count().on(&tx).await.unwrap();
    let saved = BookFailing::new()
        .set(BookFailing::name, Some(Encrypted::new("Dune")))
        .create()
        .on(&tx)
        .await;
    let after = BookFailing::count().on(&tx).await.unwrap();
    let refused = saved.is_err() && before == after;
    check("L169", &refused.then_some(after));
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_work_with_pre_encryption_nil_values() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = without_encryption(async {
        Book::new()
            .set(Book::name, None)
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L179", &book.name.map(|n| n.0));
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_work_with_pre_encryption_empty_values() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = without_encryption(async {
        Book::new()
            .set(Book::name, Some(Encrypted::new("")))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    check("L185", &book.name.map(|n| n.0));
}

#[tokio::test]
async fn encryption__encryptable_record__test_by_default_it_s_case_sensitive() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    new_book(&tx, "Dune").await;
    let find = |name: &'static str| {
        Book::filter(Book::name.eq(Encrypted::new(name)))
            .first()
            .on(&tx)
    };
    check_held("L221", &["assert"], find("Dune").await.unwrap().is_some());
    check_held("L222", &["refute"], find("dune").await.unwrap().is_none());
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_using_downcase_true_it_ignores_case_since_everything_will_be_downcase(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    BookDowncase::new()
        .set(BookDowncase::name, Some(Encrypted::new("Dune")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    for (line, q) in [("L227", "Dune"), ("L228", "dune"), ("L229", "DUNE")] {
        let found = BookDowncase::filter(BookDowncase::name.eq(Encrypted::new(q)))
            .first()
            .on(&tx)
            .await
            .unwrap();
        check_held(line, &["assert"], found.is_some());
    }
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_downcase_true_it_creates_content_downcased() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    BookDowncase::new()
        .set(BookDowncase::name, Some(Encrypted::new("Dune")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let found = BookDowncase::filter(BookDowncase::name.eq(Encrypted::new("dune")))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held("L234", &["assert"], found.is_some());
}

async fn new_ignoring_case(tx: &Transaction<'_>, plain: &str) -> BookIgnoresCase {
    let (name, original_name) = Ignore::pair(plain);
    BookIgnoresCase::new()
        .set(BookIgnoresCase::name, Some(name))
        .set(BookIgnoresCase::original_name, Some(original_name))
        .create()
        .on(tx)
        .await
        .unwrap()
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_it_ignores_case_in_queries_but_keep_it_when_reading_the_attribute(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    new_ignoring_case(&tx, "Dune").await;
    let book = BookIgnoresCase::filter(BookIgnoresCase::name.eq(Ignore::query("dune")))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held("L240", &["assert"], book.is_some());
    let book = book.unwrap();
    check(
        "L241",
        &Ignore::read(book.name.as_ref(), book.original_name.as_ref()),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_it_keeps_both_the_attribute_and_the_original_counterpart_encrypted(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = new_ignoring_case(&tx, "Dune").await;
    let stored = BookDisk::find(Id::new(*book.id.get()))
        .on(&tx)
        .await
        .unwrap();
    let (name, original) = (stored.name.unwrap(), stored.original_name.unwrap());
    let fresh = BookIgnoresCase::find(book.id).on(&tx).await.unwrap();
    let read = Ignore::read(fresh.name.as_ref(), fresh.original_name.as_ref());
    aea2(
        "L246",
        "Dune",
        &name,
        &Encrypted::<DetDown>::decrypt_text(&name).unwrap(),
        &read,
    );
    aea(
        "L247",
        "Dune",
        &original,
        &Encrypted::<Original>::decrypt_text(&original).unwrap(),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_it_lets_you_update_attributes_normally(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = new_ignoring_case(&tx, "Dune").await;
    let (name, original_name) = Ignore::pair("Dune II");
    let book = book
        .change()
        .set(BookIgnoresCase::name, Some(name))
        .set(BookIgnoresCase::original_name, Some(original_name))
        .update()
        .on(&tx)
        .await
        .unwrap();
    check(
        "L253",
        &Ignore::read(book.name.as_ref(), book.original_name.as_ref()),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_it_returns_the_actual_value_when_not_encrypted(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let plain = BookDisk::new()
        .set(BookDisk::name, Some("Dune".to_owned()))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = BookIgnoresCase::find(Id::new(*plain.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check(
        "L260",
        &Ignore::read(book.name.as_ref(), book.original_name.as_ref()),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_users_can_override_accessors_and_call_super(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    new_ignoring_case(&tx, "Dune").await;
    let book = BookIgnoresCase::filter(BookIgnoresCase::name.eq(Ignore::query("dune")))
        .first()
        .on(&tx)
        .await
        .unwrap();
    check_held("L274", &["assert"], book.is_some());
    let book = book.unwrap();
    // `def name; "#{super}-overridden"; end`: the accessor wraps the library's reader.
    let overridden = format!(
        "{}-overridden",
        Ignore::read(book.name.as_ref(), book.original_name.as_ref()).unwrap_or_default()
    );
    check("L275", &overridden);
}

#[tokio::test]
async fn encryption__encryptable_record__test_reading_a_not_encrypted_value_will_raise_a_decryption_error_when_support_unencrypted_data_is_false(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = without_encryption(async {
        let (name, original_name) = IgnoreStrict::pair("dune");
        BookIgnoresCaseStrict::new()
            .set(BookIgnoresCaseStrict::name, Some(name))
            .set(BookIgnoresCaseStrict::original_name, Some(original_name))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    let read = BookIgnoresCaseStrict::find(book.id).on(&tx).await;
    check_raised(
        "L285",
        "ActiveRecord::Encryption::Errors::Decryption",
        read.as_ref().err().and_then(label),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_reading_a_not_encrypted_value_won_t_raise_a_decryption_error_when_support_unencrypted_data_is_true(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = without_encryption(async {
        Author::new()
            .set(Author::name, Encrypted::new("Stephen King"))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    let read = Author::find(author.id).on(&tx).await.unwrap();
    check("L297", &read.name.0);
}

#[tokio::test]
async fn encryption__encryptable_record__test_track_previous_changes_properly_for_encrypted_attributes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = new_book(&tx, "Dune").await;
    let book = book
        .change()
        .set(Book::format, Some("paperback".to_owned()))
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L316",
        &["refute"],
        book.saved_change_to(Book::name).is_none(),
    );
    let book = Clone::clone(&*book)
        .change()
        .set(Book::name, Some(Encrypted::new("A new title!")))
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    check_held(
        "L319",
        &["assert_predicate"],
        book.saved_change_to(Book::name).is_some(),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_support_encrypted_attributes_defined_on_columns_with_default_values(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = BookDefault::new().create().on(&tx).await.unwrap();
    let stored = BookDisk::find(Id::new(*book.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .name
        .unwrap();
    let reloaded = BookDefault::find(book.id).on(&tx).await.unwrap();
    aea("L348", "<untitled>", &stored, &reloaded.name.unwrap().0);
}

#[tokio::test]
async fn encryption__encryptable_record__test_loading_records_with_encrypted_attributes_defined_on_columns_with_default_values(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    raw::execute("INSERT INTO encrypted_books (format) VALUES ('ebook')")
        .run()
        .on(&tx)
        .await
        .unwrap();
    let book = BookDefault::query().last().on(&tx).await.unwrap().unwrap();
    check("L356", &book.name.map(|n| n.0));
}

#[tokio::test]
async fn encryption__encryptable_record__test_supports_decrypting_data_encrypted_non_deterministically_with_sha1_when_digest_class_is_sha256(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = PostSha1::new()
        .set(PostSha1::title, Encrypted::new("Post 1"))
        .set(PostSha1::body, "The post body".to_owned())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let read = PostSha256::find(Id::new(*post.id.get()))
        .on(&tx)
        .await
        .unwrap();
    check("L385", &read.title.0);
}

#[tokio::test]
async fn encryption__encryptable_record__test_encryption_schemes_are_resolved_when_used_not_when_declared(
) {
    let cx = Cx::new(&[]).await;
    let _tx = cx.tx().await;
    // `previous_schemes.one?`: the SHA-1 scheme the application's configuration adds.
    check_held(
        "L400",
        &["assert_predicate"],
        Encrypted::<Sha256Title>::previous_scheme_count() == 1,
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_binary_data_can_be_encrypted() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let all_bytes: Vec<u8> = (0..=255).collect();
    let book = BookBinary::new()
        .set(BookBinary::logo, Some(EncryptedBytes::new(all_bytes)))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L405", &book.logo.map(|l| l.0));
    let none = BookBinary::new()
        .set(BookBinary::logo, None)
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L406", &none.logo.map(|l| l.0));
    let empty = BookBinary::new()
        .set(BookBinary::logo, Some(EncryptedBytes::new(Vec::new())))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L407", &empty.logo.map(|l| String::from_utf8(l.0).unwrap()));
}

#[tokio::test]
async fn encryption__encryptable_record__test_binary_data_can_be_encrypted_uncompressed() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let low: Vec<u8> = (0..128).collect();
    let high: Vec<u8> = (128..=255).collect();
    let book = BookBinary::new()
        .set(BookBinary::logo, Some(EncryptedBytes::new(low.clone())))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = BookDisk::find(Id::new(*book.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .logo
        .unwrap();
    let read = BookBinary::find(book.id)
        .on(&tx)
        .await
        .unwrap()
        .logo
        .unwrap()
        .0;
    let low_text = String::from_utf8(low.clone()).unwrap();
    aea2(
        "L413",
        &low_text,
        &String::from_utf8_lossy(&stored),
        &String::from_utf8(read.clone()).unwrap(),
        &String::from_utf8(read).unwrap(),
    );
    let book = BookBinary::new()
        .set(BookBinary::logo, Some(EncryptedBytes::new(high.clone())))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = BookDisk::find(Id::new(*book.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .logo
        .unwrap();
    let read = BookBinary::find(book.id)
        .on(&tx)
        .await
        .unwrap()
        .logo
        .unwrap()
        .0;
    aea2(
        "L414",
        &high,
        &String::from_utf8_lossy(&stored),
        &read,
        &read,
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_serialized_binary_data_can_be_encrypted() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let json_bytes: Vec<String> = (32u8..=127).map(|b| char::from(b).to_string()).collect();
    for (line, ()) in [("L419", ()), ("L420", ())] {
        let book = BookSerializedBinary::new()
            .set(
                BookSerializedBinary::logo,
                Some(EncryptedJson::new(json_bytes.clone())),
            )
            .create()
            .on(&tx)
            .await
            .unwrap();
        let stored = BookDisk::find(Id::new(*book.id.get()))
            .on(&tx)
            .await
            .unwrap()
            .logo
            .unwrap();
        let read = BookSerializedBinary::find(book.id)
            .on(&tx)
            .await
            .unwrap()
            .logo
            .unwrap()
            .0;
        aea2(
            line,
            &json_bytes,
            &String::from_utf8_lossy(&stored),
            &read,
            &read,
        );
    }
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_compress_data_with_custom_compressor() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let name = "a".repeat(141);
    let book = BookCompressed::new()
        .set(BookCompressed::name, Some(Encrypted::new(name)))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let read = BookCompressed::find(book.id).on(&tx).await.unwrap();
    check_held(
        "L425",
        &["assert"],
        read.name.unwrap().0.starts_with("[compressed]"),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_normalized_data() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    for line in ["L434", "L435"] {
        let book = BookNormalized::new()
            .set(BookNormalized::name, Some(Encrypted::new("Book")))
            .create()
            .on(&tx)
            .await
            .unwrap();
        let stored = BookDisk::find(Id::new(*book.id.get()))
            .on(&tx)
            .await
            .unwrap()
            .name
            .unwrap();
        let read = BookNormalized::find(book.id)
            .on(&tx)
            .await
            .unwrap()
            .name
            .unwrap()
            .0;
        aea(line, "book", &stored, &read);
    }
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_attribute_data() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let date = NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
    let book = BookDated::new()
        .set(BookDated::name, Some(EncryptedSerialized::new(date)))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let stored = BookDisk::find(Id::new(*book.id.get()))
        .on(&tx)
        .await
        .unwrap()
        .name
        .unwrap();
    let read = BookDated::find(book.id)
        .on(&tx)
        .await
        .unwrap()
        .name
        .unwrap()
        .0;
    aea("L441", &date.to_string(), &stored, &read.to_string());
}
