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

use super::common::{assert_encrypted_attribute, check_unreadable, SALT};
use super::models::{config, EncAuthor, EncBook, IcBook, IcName};

// ---- schemes ---------------------------------------------------------------------------------

/// Rails' test derivation: `hash_digest_class` is SHA-1 unless configured (`encryption/config.rb:58`).
fn provider(secret: &str) -> DerivedSecretKeyProvider {
    DerivedSecretKeyProvider::with_digest(&[secret], SALT, Digest::Sha1)
}

static LENIENT: OnceLock<Encryptor> = OnceLock::new();
/// `ActiveRecord::Encryption.config.support_unencrypted_data = true`.
pub fn lenient() -> &'static Encryptor {
    LENIENT.get_or_init(|| Encryptor::new(&config(true)).unwrap())
}
static STRICT: OnceLock<Encryptor> = OnceLock::new();
/// The configuration of `cases/helper.rb`, which does not support clear text.
pub fn strict() -> &'static Encryptor {
    STRICT.get_or_init(|| Encryptor::new(&config(false)).unwrap())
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
scheme!(Rand, strict());
#[rustfmt::skip]
scheme!(Det, strict(), const DETERMINISTIC: bool = true;);
#[rustfmt::skip]
scheme!(
    DetDown,
    strict(),
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
);

// `Det` and `Rand` on a column whose database default is `<untitled>`.
#[rustfmt::skip]
scheme!(
    DetUntitled,
    strict(),
    const DETERMINISTIC: bool = true;
    const COLUMN_DEFAULT: Option<&'static str> = Some("<untitled>");
);
#[rustfmt::skip]
scheme!(
    RandUntitled,
    strict(),
    const COLUMN_DEFAULT: Option<&'static str> = Some("<untitled>");
);

static BODY_PROV: OnceLock<DerivedSecretKeyProvider> = OnceLock::new();
fn body_provider() -> &'static DerivedSecretKeyProvider {
    BODY_PROV.get_or_init(|| provider("my post body secret!"))
}
#[rustfmt::skip]
scheme!(
    BodyOwn,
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
    AUTHOR_KEY.get_or_init(|| provider("some secret key!"))
}
#[rustfmt::skip]
scheme!(
    AuthorOwn,
    strict(),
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
    strict(),
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(&FAILING)
    }
);

struct Tagging;
impl Compressor for Tagging {
    fn deflate(data: &[u8]) -> Vec<u8> {
        [b"[compressed] ".as_slice(), data].concat()
    }
    fn inflate(data: &[u8]) -> Res<Vec<u8>> {
        Ok(data.to_vec())
    }
}
static TAGGING: OnceLock<Encryptor> = OnceLock::new();
fn tagging() -> &'static Encryptor {
    TAGGING.get_or_init(|| {
        Encryptor::new(&config(false))
            .unwrap()
            .with_compressor::<Tagging>(true)
    })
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

static CONFIGURED: OnceLock<&'static [Previous]> = OnceLock::new();
// Declared before the configuration is set: the previous schemes are asked for at each use.
#[rustfmt::skip]
scheme!(
    ConfiguredLater,
    sha256(),
    fn previous() -> &'static [Previous] {
        CONFIGURED.get().copied().unwrap_or_default()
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
pub struct PostWrongKey {
    pub id: Id<PostWrongKey>,
    pub title: Encrypted<Rand>,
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
fn lower(name: Encrypted<RandUntitled>) -> Option<Encrypted<RandUntitled>> {
    Some(Encrypted::new(name.0.to_lowercase()))
}
fn lower_bytes(logo: EncryptedBytes<Rand>) -> Option<EncryptedBytes<Rand>> {
    Some(EncryptedBytes::new(logo.0.to_ascii_lowercase()))
}
#[model(table_name = "encrypted_books")]
pub struct BookNormalized {
    pub id: Id<BookNormalized, i32>,
    #[column(normalize = lower)]
    pub name: Option<Encrypted<RandUntitled>>,
    #[column(normalize = lower_bytes)]
    pub logo: Option<EncryptedBytes<Rand>>,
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
scheme!(Original, strict());
#[model(table_name = "encrypted_books")]
pub struct BookIgnoresCase {
    pub id: Id<BookIgnoresCase, i32>,
    pub name: Option<Encrypted<DetDown>>,
    pub original_name: Option<Encrypted<Original>>,
}
type Ignore = IgnoreCase<DetDown, Original>;
/// `Class.new(EncryptedBookThatIgnoresCase) { self.table_name = "books"; def name; "#{super}-overridden"; end }`.
#[model(table_name = "books")]
pub struct OverridingBook {
    pub id: Id<OverridingBook, i32>,
    pub name: Option<Encrypted<DetDown>>,
    pub original_name: Option<Encrypted<Original>>,
}
/// The column constant has the attribute's name on the model itself, so the reader is a trait's.
trait OverriddenName {
    fn name(&self) -> String;
}
impl OverriddenName for OverridingBook {
    fn name(&self) -> String {
        let read = Ignore::read(self.name.as_ref(), self.original_name.as_ref());
        format!("{}-overridden", read.unwrap_or_default())
    }
}
/// `EncryptedBook` with its `created_at`, where clear text is supported.
#[model(table_name = "encrypted_books")]
pub struct BookTimed {
    pub id: Id<BookTimed, i32>,
    pub name: Option<Encrypted<super::models::Det>>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
}
/// `EncryptedBook` whose `name` is left to the database's default.
#[model(table_name = "encrypted_books")]
pub struct BookLeavingDefault {
    pub id: Id<BookLeavingDefault, i32>,
    #[column(default)]
    pub name: Option<Encrypted<DetUntitled>>,
    pub format: Option<String>,
}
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
    pub long_state: AsText<Json<Vec<String>>>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Colors {
    pub color: String,
}
#[model(table_name = "traffic_lights")]
pub struct LightWithStore {
    pub id: Id<LightWithStore>,
    pub state: Option<EncryptedSerialized<Colors, Rand>>,
    pub long_state: AsText<Json<Vec<String>>>,
}
#[model(table_name = "traffic_lights")]
pub struct LightDisk {
    pub id: Id<LightDisk>,
    pub state: Option<String>,
}

// ---- helpers ---------------------------------------------------------------------------------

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

/// `assert_encrypted_attribute(post, :title, _)`.
async fn assert_title(tx: &Transaction<'_>, line: &str, post: &Post) {
    assert_encrypted_attribute!(
        line,
        tx,
        *post,
        PostDisk,
        |p: &Post| p.title.0.clone(),
        |d: &PostDisk| d.title.clone(),
        |s: &String| Encrypted::<Rand>::decrypt_text(s).unwrap()
    );
}
/// `assert_encrypted_attribute(post, :body, _)`.
async fn assert_body(tx: &Transaction<'_>, line: &str, post: &Post) {
    assert_encrypted_attribute!(
        line,
        tx,
        *post,
        PostDisk,
        |p: &Post| p.body.0.clone(),
        |d: &PostDisk| d.body.clone(),
        |s: &String| Encrypted::<BodyOwn>::decrypt_text(s).unwrap()
    );
}
/// The value `EncryptedSerialized` stores: the encrypted JSON text.
fn open_json(stored: &str) -> Value {
    serde_json::from_str(&Encrypted::<Rand>::decrypt_text(stored).unwrap()).unwrap()
}
/// The stored bytes of a binary attribute, decrypted.
fn open_bytes(stored: &[u8]) -> Vec<u8> {
    strict()
        .decrypt_json_bytes(stored, false, None, None)
        .unwrap()
}

// ---- rows ------------------------------------------------------------------------------------

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_the_attribute_seamlessly_when_creating_and_updating_records(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = new_post(&tx, TITLE, "take cover!").await;
    assert_title(&tx, "L14", &post).await;
    let post = post
        .change()
        .set(Post::title, Encrypted::new("The Klingons are coming!"))
        .update()
        .on(&tx)
        .await
        .unwrap();
    assert_title(&tx, "L17", &post).await;
    let post = post
        .change()
        .set(Post::title, Encrypted::new("You sure?"))
        .update()
        .on(&tx)
        .await
        .unwrap();
    assert_title(&tx, "L21", &post).await;
    let post = post
        .change()
        .set(Post::title, Encrypted::new("The Klingons are leaving!"))
        .update()
        .on(&tx)
        .await
        .unwrap();
    assert_title(&tx, "L25", &post).await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_attribute_is_not_accessible_with_the_wrong_key() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = new_post(&tx, TITLE, "take cover!").await;
    // `post.reload.tags_count`: regular attributes are readable.
    let _ = post.reload().on(&tx).await.unwrap().tags_count;
    // The keys of the body's provider are replaced: the body, and so the row that holds it, cannot be read.
    let wrong = PostWrongKey::find(Id::new(*post.id.get())).on(&tx).await;
    check_unreadable("L33", &wrong);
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
    check_unreadable("L51", &post1.reload().on(&tx).await);
    check_unreadable("L56", &post2.reload().on(&tx).await);
    with_encryption_context(ctx("first"), async {
        check("L62", &post1.reload().on(&tx).await.unwrap().title.0);
        check_unreadable("L65", &post2.reload().on(&tx).await);
    })
    .await;
    with_encryption_context(ctx("second"), async {
        check("L72", &post2.reload().on(&tx).await.unwrap().title.0);
        check_unreadable("L75", &post1.reload().on(&tx).await);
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

async fn new_light(tx: &Transaction<'_>) -> Light {
    Light::new()
        .set(Light::state, Some(EncryptedSerialized::new(states())))
        .set(Light::long_state, AsText(Json(states())))
        .create()
        .on(tx)
        .await
        .unwrap()
}
/// `assert_encrypted_attribute(traffic_light, :state, _)`.
async fn assert_light(tx: &Transaction<'_>, line: &str, light: &Light) {
    assert_encrypted_attribute!(
        line,
        tx,
        *light,
        LightDisk,
        |l: &Light| l.state.as_ref().map(|s| s.0.clone()),
        |d: &LightDisk| d.state.clone().unwrap(),
        open_json
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_serialized_attributes() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let light = new_light(&tx).await;
    assert_light(&tx, "L92", &light).await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_serialized_attributes_where_encrypts_is_declared_first(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // One type says both `serialize` and `encrypts`: there is no order to declare them in.
    let light = new_light(&tx).await;
    assert_light(&tx, "L98", &light).await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_store_attributes_with_accessors() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `create!(color: "red")`: a typed store has a field where Rails has an accessor, and is set as a whole.
    let light = LightWithStore::new()
        .set(
            LightWithStore::state,
            Some(EncryptedSerialized::new(Colors {
                color: "red".into(),
            })),
        )
        .set(LightWithStore::long_state, AsText(Json(states())))
        .create()
        .on(&tx)
        .await
        .unwrap();
    check("L103", &light.state.as_ref().unwrap().0.color);
    assert_encrypted_attribute!(
        "L104",
        &tx,
        light,
        LightDisk,
        |l: &LightWithStore| l.state.as_ref().map(|s| json!(s.0)),
        |d: &LightDisk| d.state.clone().unwrap(),
        open_json
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_configure_a_custom_key_provider_on_a_per_record_class_basis_through_the_key_provider_option(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = new_post(&tx, TITLE, "take cover!").await;
    assert_body(&tx, "L109", &post).await;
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
    assert_encrypted_attribute!(
        "L114",
        &tx,
        author,
        AuthorDisk,
        |a: &AuthorWithKey| a.name.0.clone(),
        |d: &AuthorDisk| d.name.clone(),
        |s: &String| Encrypted::<AuthorOwn>::decrypt_text(s).unwrap()
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_multiple_attributes_with_different_options_at_the_same_time(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let post = new_post(&tx, TITLE, BODY).await;
    assert_title(&tx, "L122", &post).await;
    assert_body(&tx, "L123", &post).await;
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
    let made = new_book(&tx, "Dune").await;
    let find = |name: &'static str| Book::find_by(Book::name.eq(Encrypted::new(name))).on(&tx);
    check_held(
        "L146",
        &["assert"],
        find("Dune").await.unwrap() == Some(made),
    );
    let none = find("not Dune").await.unwrap();
    check("L147", &none.map(|b| b.id));
    let dunes = Book::filter(Book::name.eq(Encrypted::new("Dune")));
    let count = dunes.count().on(&tx).await.unwrap();
    check("L149", &count);
}

#[tokio::test]
async fn encryption__encryptable_record__test_deterministic_attributes_can_be_created_by_passing_deterministic_true(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let one = new_book(&tx, "Dune").await.ciphertext_for("name");
    let two = new_book(&tx, "Dune").await.ciphertext_for("name");
    check("L156", &(one == two).then_some(two));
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
    // `Errors::Encryption` of the key provider (L170) reaches the caller as a value that cannot be written.
    let refused = matches!(
        &saved,
        Err(loco_orm::Error::UnstorableValue { column: Some(column), message })
            if column == "name" && message == "value cannot be encrypted: cannot encrypt"
    );
    check("L169", &(refused && before == after).then_some(after));
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_work_with_pre_encryption_nil_values() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = without_encryption(async {
        EncBook::new()
            .set(EncBook::name, None)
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
        EncBook::new()
            .set(EncBook::name, Some(Encrypted::new("")))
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
    let made = new_book(&tx, "Dune").await;
    let find = |name: &'static str| Book::find_by(Book::name.eq(Encrypted::new(name))).on(&tx);
    check_held(
        "L221",
        &["assert"],
        find("Dune").await.unwrap() == Some(made),
    );
    check("L222", &find("dune").await.unwrap().map(|b| b.id));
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
        let found = BookDowncase::find_by(BookDowncase::name.eq(Encrypted::new(q)))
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
    let found = BookDowncase::find_by(BookDowncase::name.eq(Encrypted::new("dune")))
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
    let book = BookIgnoresCase::find_by(BookIgnoresCase::name.eq(Ignore::query("dune")))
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
    assert_encrypted_attribute!(
        "L246",
        &tx,
        book,
        BookDisk,
        |b: &BookIgnoresCase| Ignore::read(b.name.as_ref(), b.original_name.as_ref()),
        |b: &BookIgnoresCase| b.name.as_ref().map(|n| n.0.clone()),
        |d: &BookDisk| d.name.clone().unwrap(),
        |s: &String| Encrypted::<DetDown>::decrypt_text(s).unwrap()
    );
    assert_encrypted_attribute!(
        "L247",
        &tx,
        book,
        BookDisk,
        |b: &BookIgnoresCase| b.original_name.as_ref().map(|n| n.0.clone()),
        |d: &BookDisk| d.original_name.clone().unwrap(),
        |s: &String| Encrypted::<Original>::decrypt_text(s).unwrap()
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_it_lets_you_update_attributes_normally(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = new_ignoring_case(&tx, "Dune").await;
    // Rails' `name=` writes `original_name` too; here the pair is set, so that one call does both is left out.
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
    // `create_unencrypted_book_ignoring_case name: "Dune"` (`encryption/helper.rb`).
    let (name, original_name) = IcName::pair("Dune");
    let book = without_encryption(async {
        IcBook::new()
            .set(IcBook::name, Some(name))
            .set(IcBook::original_name, Some(original_name))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    raw::execute(&format!(
        "UPDATE encrypted_books SET name = 'Dune' WHERE id = {}",
        book.id.get()
    ))
    .run()
    .on(&tx)
    .await
    .unwrap();
    let book = book.reload().on(&tx).await.unwrap();
    check(
        "L260",
        &IcName::read(book.name.as_ref(), book.original_name.as_ref()),
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_users_can_override_accessors_and_call_super(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let (name, original_name) = Ignore::pair("Dune");
    OverridingBook::new()
        .set(OverridingBook::name, Some(name))
        .set(OverridingBook::original_name, Some(original_name))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let book = OverridingBook::find_by(OverridingBook::name.eq(Ignore::query("dune")))
        .on(&tx)
        .await
        .unwrap();
    check_held("L274", &["assert"], book.is_some());
    let book = book.unwrap().reload().on(&tx).await.unwrap();
    check("L275", &book.name());
}

#[tokio::test]
async fn encryption__encryptable_record__test_reading_a_not_encrypted_value_will_raise_a_decryption_error_when_support_unencrypted_data_is_false(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = without_encryption(async { new_ignoring_case(&tx, "dune").await }).await;
    // Rails decrypts when the attribute is read, loco-orm when the row is.
    check_unreadable("L285", &book.reload().on(&tx).await);
}

#[tokio::test]
async fn encryption__encryptable_record__test_reading_a_not_encrypted_value_won_t_raise_a_decryption_error_when_support_unencrypted_data_is_true(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let author = without_encryption(async {
        EncAuthor::new()
            .set(EncAuthor::name, Encrypted::new("Stephen King"))
            .create()
            .on(&tx)
            .await
            .unwrap()
    })
    .await;
    // Rails decrypts when the attribute is read, loco-orm when the row is: the record and the row read again agree.
    let read = author.reload().on(&tx).await.unwrap().name.0;
    check("L297", &(read == author.name.0).then_some(read));
}

#[tokio::test]
async fn encryption__encryptable_record__test_track_previous_changes_properly_for_encrypted_attributes(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = BookTimed::new()
        .set(BookTimed::name, Some(Encrypted::new("Dune")))
        .create()
        .on(&tx)
        .await
        .unwrap();
    let an_hour_ago = chrono::Utc::now().naive_utc() - chrono::Duration::hours(1);
    let saved = book
        .change()
        .set(BookTimed::created_at, Some(an_hour_ago))
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    let changed =
        |book: &loco_orm::Saved<BookTimed>| book.saved_change_to(BookTimed::name).is_some();
    check("L316", &changed(&saved));
    let saved = Clone::clone(&*saved)
        .change()
        .set(BookTimed::name, Some(Encrypted::new("A new title!")))
        .update_saved()
        .on(&tx)
        .await
        .unwrap();
    check("L319", &changed(&saved));
}

#[tokio::test]
async fn encryption__encryptable_record__test_support_encrypted_attributes_defined_on_columns_with_default_values(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let book = BookDefault::new().create().on(&tx).await.unwrap();
    assert_encrypted_attribute!(
        "L348",
        &tx,
        book,
        BookDisk,
        |b: &BookDefault| b.name.as_ref().map(|n| n.0.clone()),
        |d: &BookDisk| d.name.clone().unwrap(),
        |s: &String| Encrypted::<Det>::decrypt_text(s).unwrap()
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_loading_records_with_encrypted_attributes_defined_on_columns_with_default_values(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    BookLeavingDefault::insert_all([
        BookLeavingDefault::new().set(BookLeavingDefault::format, Some("ebook".to_owned()))
    ])
    .on_conflict_ignore()
    .insert()
    .run()
    .on(&tx)
    .await
    .unwrap();
    let book = BookLeavingDefault::query().last().on(&tx).await.unwrap();
    check("L356", &book.unwrap().name.map(|n| n.0));
}

#[tokio::test]
async fn encryption__encryptable_record__test_supports_decrypting_data_encrypted_non_deterministically_with_sha1_when_digest_class_is_sha256(
) {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    PostSha1::new()
        .set(PostSha1::title, Encrypted::new("Post 1"))
        .set(PostSha1::body, "The post body".to_owned())
        .create()
        .on(&tx)
        .await
        .unwrap();
    let last = PostSha256::query().last().on(&tx).await.unwrap();
    check("L385", &last.map(|p| p.title.0));
}

#[tokio::test]
async fn encryption__encryptable_record__test_encryption_schemes_are_resolved_when_used_not_when_declared(
) {
    let _cx = Cx::new(&[]).await;
    let previous_schemes = Encrypted::<ConfiguredLater>::previous_scheme_count;
    let when_declared = previous_schemes();
    // `ActiveRecord::Encryption.configure`, with the SHA-1 scheme `support_sha1_for_non_deterministic_encryption` adds.
    CONFIGURED.set(sha1_previous()).unwrap_or_default();
    check_held(
        "L400",
        &["assert_predicate"],
        when_declared == 0 && previous_schemes() == 1,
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

/// `assert_encrypted_attribute EncryptedBookWithBinary.create!(logo: bytes), :logo, bytes`.
async fn assert_logo(tx: &Transaction<'_>, line: &str, bytes: Vec<u8>) {
    let book = BookBinary::new()
        .set(BookBinary::logo, Some(EncryptedBytes::new(bytes)))
        .create()
        .on(tx)
        .await
        .unwrap();
    assert_encrypted_attribute!(
        line,
        tx,
        book,
        BookDisk,
        |b: &BookBinary| b.logo.as_ref().map(|l| l.0.clone()),
        |d: &BookDisk| d.logo.clone().unwrap(),
        open_bytes
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_binary_data_can_be_encrypted_uncompressed() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    assert_logo(&tx, "L413", (0..128).collect()).await;
    assert_logo(&tx, "L414", (128..=255).collect()).await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_serialized_binary_data_can_be_encrypted() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    let json_bytes: Vec<String> = (32u8..=127).map(|b| char::from(b).to_string()).collect();
    // `serialize` before `encrypts` and after it: one type says both, there is no order to declare them in.
    for line in ["L419", "L420"] {
        let book = BookSerializedBinary::new()
            .set(
                BookSerializedBinary::logo,
                Some(EncryptedJson::new(json_bytes.clone())),
            )
            .create()
            .on(&tx)
            .await
            .unwrap();
        assert_encrypted_attribute!(
            line,
            &tx,
            book,
            BookDisk,
            |b: &BookSerializedBinary| b.logo.as_ref().map(|l| l.0.clone()),
            |d: &BookDisk| d.logo.clone().unwrap(),
            |s: &Vec<u8>| serde_json::from_slice::<Value>(&open_bytes(s)).unwrap()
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
    check("L425", &book.name.unwrap().0.starts_with("[compressed]"));
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_normalized_data() {
    let cx = Cx::new(&[]).await;
    let tx = cx.tx().await;
    // `normalizes` before `encrypts` and after it: both are part of one field, there is no order to declare them in.
    for line in ["L434", "L435"] {
        let book = BookNormalized::new()
            .set(BookNormalized::name, Some(Encrypted::new("Book")))
            .create()
            .on(&tx)
            .await
            .unwrap();
        assert_encrypted_attribute!(
            line,
            &tx,
            book,
            BookDisk,
            |b: &BookNormalized| b.name.as_ref().map(|n| n.0.clone()),
            |d: &BookDisk| d.name.clone().unwrap(),
            |s: &String| Encrypted::<Rand>::decrypt_text(s).unwrap()
        );
    }
    for line in ["L436", "L437"] {
        let book = BookNormalized::new()
            .set(
                BookNormalized::logo,
                Some(EncryptedBytes::new(b"Book".to_vec())),
            )
            .create()
            .on(&tx)
            .await
            .unwrap();
        assert_encrypted_attribute!(
            line,
            &tx,
            book,
            BookDisk,
            |b: &BookNormalized| b.logo.as_ref().map(|l| l.0.clone()),
            |d: &BookDisk| d.logo.clone().unwrap(),
            open_bytes
        );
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
    assert_encrypted_attribute!(
        "L441",
        &tx,
        book,
        BookDisk,
        |b: &BookDated| b.name.as_ref().map(|n| n.0),
        |d: &BookDisk| d.name.clone().unwrap(),
        open_json
    );
}
