//! Rails `encryption/encryptable_record_test.rb` rows: encrypted attributes on a record, ported
//! to typed models. Each test is named by its manifest id; a database row runs on SQLite, then on
//! Postgres when `ORM_PG_URL` is set. Rows that rest on Ruby-only machinery (string encodings,
//! `Marshal`, a column-size validation the adapters here do not report) are listed in
//! `enc_rows_record.impossible.txt`.
#![allow(
    non_snake_case,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use crate::scratch;
use chrono::NaiveDate;
use loco_orm::crypto::{
    Compressor, Digest, EncryptionError, ErrorKind, Key, KeyGenerator, Message, Res,
};
use loco_orm::encryption::{EncryptedRecord, EncryptedSerialized, Previous};
use loco_orm::encryption_context::{
    with_encryption_context, without_encryption, EncryptionContext,
};
use loco_orm::key_provider::{DeterministicKeyProvider, KeyProvider, StaticKeyProvider};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{
    Encrypted, EncryptedBytes, EncryptedJson, EncryptionConfig, Encryptor, IgnoreCase, Scheme,
};
use std::future::Future;
use std::sync::OnceLock;

// ---- keys and schemes ------------------------------------------------------------------------

fn config(support_unencrypted: bool) -> EncryptionConfig {
    serde_json::from_value(serde_json::json!({
        "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s",
        "support_unencrypted_data": support_unencrypted,
    }))
    .unwrap()
}

static STRICT: OnceLock<Encryptor> = OnceLock::new();
fn strict() -> &'static Encryptor {
    STRICT.get_or_init(|| Encryptor::new(&config(false)).unwrap())
}
static LENIENT: OnceLock<Encryptor> = OnceLock::new();
fn lenient() -> &'static Encryptor {
    LENIENT.get_or_init(|| Encryptor::new(&config(true)).unwrap())
}

/// A provider whose key is derived from `password`, standing in for a per-class key.
fn derived(password: &str) -> StaticKeyProvider {
    StaticKeyProvider::new(vec![Key::derive_from(password, "s")])
}
static BODY_PROVIDER: OnceLock<StaticKeyProvider> = OnceLock::new();
fn body_provider() -> &'static StaticKeyProvider {
    BODY_PROVIDER.get_or_init(|| derived("body-key"))
}
static AUTHOR_PROVIDER: OnceLock<StaticKeyProvider> = OnceLock::new();
fn author_provider() -> &'static StaticKeyProvider {
    AUTHOR_PROVIDER.get_or_init(|| derived("author-key"))
}
static WRONG_PROVIDER: OnceLock<StaticKeyProvider> = OnceLock::new();
fn wrong_provider() -> &'static StaticKeyProvider {
    WRONG_PROVIDER.get_or_init(|| derived("some-other-key"))
}

/// `Encryption` error on every write (Rails `FailingKeyProvider`).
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

/// Rails' test compressor: tags the payload, and reads it back untouched.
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
    TAGGING.get_or_init(|| {
        Encryptor::new(&config(false))
            .unwrap()
            .with_compressor::<Tagging>(true)
    })
}

/// The keys of an application whose derivation used another digest (the `previous:` scheme of
/// the digest-migration row). SHA-1 is not offered by the crypto layer, so SHA-512 stands in for
/// the older digest.
static OLD_DIGEST: OnceLock<Encryptor> = OnceLock::new();
fn old_digest() -> &'static Encryptor {
    OLD_DIGEST.get_or_init(|| {
        let key = Key::new(KeyGenerator::new("s", Digest::Sha512).derive_key_from("p", 32));
        Encryptor::with_providers(
            StaticKeyProvider::new(vec![key]),
            DeterministicKeyProvider::new(&["d"], "s").unwrap(),
            false,
            false,
        )
    })
}
fn old_digest_previous() -> &'static [Previous] {
    static P: [Previous; 1] = [Previous {
        encryptor: old_digest,
        deterministic: false,
        downcase: false,
    }];
    &P
}

macro_rules! scheme {
    ($name:ident, $enc:expr $(, $($item:tt)*)?) => {
        pub struct $name;
        impl Scheme for $name {
            fn encryptor() -> &'static Encryptor {
                $enc
            }
            $($($item)*)?
        }
    };
}

#[rustfmt::skip]
scheme!(Rand, strict());
#[rustfmt::skip]
scheme!(RandLenient, lenient());
#[rustfmt::skip]
scheme!(Det, strict(), const DETERMINISTIC: bool = true;);
#[rustfmt::skip]
scheme!(DetLenient, lenient(), const DETERMINISTIC: bool = true;);
#[rustfmt::skip]
scheme!(
    DetDown,
    strict(),
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
);
#[rustfmt::skip]
scheme!(
    BodyOwn,
    strict(),
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(body_provider())
    }
);
#[rustfmt::skip]
scheme!(
    BodyWrong,
    strict(),
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(wrong_provider())
    }
);
#[rustfmt::skip]
scheme!(
    AuthorOwn,
    strict(),
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(author_provider())
    }
);
#[rustfmt::skip]
scheme!(
    Failing,
    strict(),
    const DETERMINISTIC: bool = true;
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(&FAILING)
    }
);
#[rustfmt::skip]
scheme!(Compress, tagging());
#[rustfmt::skip]
scheme!(
    NewDigest,
    strict(),
    fn previous() -> &'static [Previous] {
        old_digest_previous()
    }
);
#[rustfmt::skip]
scheme!(OldDigest, old_digest());
// `ignore_case`: a folded, queryable column and a case-keeping `original_` column.
#[rustfmt::skip]
scheme!(
    Folded,
    strict(),
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
);
#[rustfmt::skip]
scheme!(Original, strict());
#[rustfmt::skip]
scheme!(
    FoldedLenient,
    lenient(),
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
);
#[rustfmt::skip]
scheme!(OriginalLenient, lenient());

type Ignore = IgnoreCase<Folded, Original>;
type IgnoreLenient = IgnoreCase<FoldedLenient, OriginalLenient>;

// ---- models ----------------------------------------------------------------------------------

#[model(table_name = "er_record_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<Encrypted<Rand>>,
    pub body: Option<Encrypted<BodyOwn>>,
    pub tags_count: Option<i32>,
}
/// The same table with the body under another key.
#[model(table_name = "er_record_posts")]
pub struct PostWrongKey {
    pub id: Id<PostWrongKey>,
    pub title: Option<Encrypted<Rand>>,
    pub body: Option<Encrypted<BodyWrong>>,
}
#[model(table_name = "er_record_posts")]
pub struct PostDisk {
    pub id: Id<PostDisk>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub tags_count: Option<i32>,
}
#[model(table_name = "er_record_posts")]
pub struct PostOldDigest {
    pub id: Id<PostOldDigest>,
    pub title: Option<Encrypted<OldDigest>>,
}
#[model(table_name = "er_record_posts")]
pub struct PostNewDigest {
    pub id: Id<PostNewDigest>,
    pub title: Option<Encrypted<NewDigest>>,
}

#[model(table_name = "er_record_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: Option<Encrypted<Rand>>,
}
#[model(table_name = "er_record_authors")]
pub struct AuthorLenient {
    pub id: Id<AuthorLenient>,
    pub name: Option<Encrypted<RandLenient>>,
}
#[model(table_name = "er_record_authors")]
pub struct AuthorWithKey {
    pub id: Id<AuthorWithKey>,
    pub name: Option<Encrypted<AuthorOwn>>,
}
#[model(table_name = "er_record_authors")]
pub struct AuthorDisk {
    pub id: Id<AuthorDisk>,
    pub name: Option<String>,
}

#[model(table_name = "er_record_books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: Option<Encrypted<Det>>,
    pub format: Option<String>,
}
#[model(table_name = "er_record_books")]
pub struct BookLenient {
    pub id: Id<BookLenient>,
    pub name: Option<Encrypted<DetLenient>>,
}
#[model(table_name = "er_record_books")]
pub struct BookDowncase {
    pub id: Id<BookDowncase>,
    pub name: Option<Encrypted<DetDown>>,
}
#[model(table_name = "er_record_books")]
pub struct BookFailing {
    pub id: Id<BookFailing>,
    pub name: Option<Encrypted<Failing>>,
}
#[model(table_name = "er_record_books")]
pub struct BookCompressed {
    pub id: Id<BookCompressed>,
    pub name: Option<Encrypted<Compress>>,
}
#[model(table_name = "er_record_books")]
pub struct BookIgnoresCase {
    pub id: Id<BookIgnoresCase>,
    pub name: Option<Encrypted<Folded>>,
    pub original_name: Option<Encrypted<Original>>,
}
#[model(table_name = "er_record_books")]
pub struct BookIgnoresCaseLenient {
    pub id: Id<BookIgnoresCaseLenient>,
    pub name: Option<Encrypted<FoldedLenient>>,
    pub original_name: Option<Encrypted<OriginalLenient>>,
}
impl BookIgnoresCaseLenient {
    /// `def name; "#{super}-overridden"; end`: the accessor wraps the library's reader.
    fn name_overridden(&self) -> String {
        let name = IgnoreLenient::read(self.name.as_ref(), self.original_name.as_ref());
        format!("{}-overridden", name.unwrap_or_default())
    }
}
#[model(table_name = "er_record_books")]
pub struct BookBinary {
    pub id: Id<BookBinary>,
    pub logo: Option<EncryptedBytes<Rand>>,
}
#[model(table_name = "er_record_books")]
pub struct BookSerializedBinary {
    pub id: Id<BookSerializedBinary>,
    pub logo: Option<EncryptedJson<Vec<String>, Rand>>,
}
#[model(table_name = "er_record_books")]
pub struct BookNormalized {
    pub id: Id<BookNormalized>,
    #[column(normalize = lower)]
    pub name: Option<Encrypted<Det>>,
}
#[model(table_name = "er_record_books")]
pub struct BookDated {
    pub id: Id<BookDated>,
    pub name: Option<EncryptedSerialized<NaiveDate, Rand>>,
}
#[model(table_name = "er_record_books")]
pub struct BookDisk {
    pub id: Id<BookDisk>,
    pub name: Option<String>,
    pub original_name: Option<String>,
    pub logo: Option<Vec<u8>>,
    pub format: Option<String>,
}

/// `normalizes :name, with: -> name { name.downcase }`.
#[allow(
    clippy::needless_pass_by_value,
    reason = "the signature matches its callers, which pass owned values"
)]
#[allow(
    clippy::unnecessary_wraps,
    reason = "the return type matches the signature its caller expects"
)]
fn lower(name: Encrypted<Det>) -> Option<Encrypted<Det>> {
    Some(Encrypted::new(name.0.to_lowercase()))
}

/// A column default: a new record starts with this title (the schema's `default: "<untitled>"`).
fn untitled() -> Encrypted<DetDefault> {
    Encrypted::new("<untitled>")
}
#[rustfmt::skip]
scheme!(DetDefault, strict(), const DETERMINISTIC: bool = true;);
#[model(table_name = "er_record_books")]
pub struct BookWithDefault {
    pub id: Id<BookWithDefault>,
    #[column(initial = untitled)]
    pub name: Option<Encrypted<DetDefault>>,
}
/// The table whose `name` column carries a database default.
#[model(table_name = "er_record_defaults")]
pub struct DefaultedBook {
    pub id: Id<DefaultedBook>,
    pub name: Option<Encrypted<DetLenient>>,
    pub format: Option<String>,
}

#[model(table_name = "er_record_lights")]
pub struct Light {
    pub id: Id<Light>,
    pub state: Option<EncryptedSerialized<Vec<String>, Rand>>,
    pub long_state: Option<EncryptedSerialized<Vec<String>, Rand>>,
}
/// The second declaration order of the serialized attribute: its own scheme.
#[model(table_name = "er_record_lights")]
pub struct LightFirst {
    pub id: Id<LightFirst>,
    pub state: Option<EncryptedSerialized<Vec<String>, Det>>,
    pub long_state: Option<EncryptedSerialized<Vec<String>, Det>>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Colors {
    pub color: String,
}
#[model(table_name = "er_record_lights")]
pub struct LightWithStore {
    pub id: Id<LightWithStore>,
    pub state: Option<EncryptedSerialized<Colors, Rand>>,
    pub long_state: Option<EncryptedSerialized<Vec<String>, Rand>>,
}
#[model(table_name = "er_record_lights")]
pub struct LightDisk {
    pub id: Id<LightDisk>,
    pub state: Option<String>,
}

// ---- harness ---------------------------------------------------------------------------------

const TABLES: [&str; 4] = [
    "er_record_posts",
    "er_record_books",
    "er_record_authors",
    "er_record_lights",
];

async fn schema(db: &Db, pg: bool) {
    let (pk, blob) = if pg {
        ("BIGSERIAL PRIMARY KEY", "BYTEA")
    } else {
        ("INTEGER PRIMARY KEY", "BLOB")
    };
    for t in TABLES.iter().chain(&["er_record_defaults"]) {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
    for sql in [
        format!("CREATE TABLE er_record_posts (id {pk}, title TEXT, body TEXT, tags_count INTEGER)"),
        format!(
            "CREATE TABLE er_record_books (id {pk}, name TEXT, original_name TEXT, logo {blob}, format TEXT)"
        ),
        format!("CREATE TABLE er_record_authors (id {pk}, name TEXT)"),
        format!("CREATE TABLE er_record_lights (id {pk}, state TEXT, long_state TEXT)"),
        format!(
            "CREATE TABLE er_record_defaults (id {pk}, name TEXT DEFAULT '<untitled>', format TEXT)"
        ),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
}

static PG_LOCK: scratch::Serial = scratch::Serial::new("enc_rows_record_PG_LOCK");

/// Run `body` on a fresh SQLite database, then on Postgres when `ORM_PG_URL` is set.
async fn on_both<F, Fut>(body: F)
where
    F: Fn(Db) -> Fut,
    Fut: Future<Output = ()>,
{
    let lite = Db::connect("sqlite::memory:").await.unwrap();
    schema(&lite, false).await;
    body(lite).await;
    let Ok(url) = crate::common::pg_url() else {
        eprintln!("enc_rows_record: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let _guard = PG_LOCK.lock().await;
    let pg = Db::connect(&url).await.unwrap();
    schema(&pg, true).await;
    body(pg.clone()).await;
    for t in TABLES.iter().chain(&["er_record_defaults"]) {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(&pg)
            .await
            .unwrap();
    }
}

const TITLE: &str = "The Starfleet is here!";
const BODY: &str = "<p>the Starfleet is here, we are safe now!</p>";

async fn new_post(db: &Db, title: &str, body: &str) -> Post {
    Post::new()
        .set(Post::title, Some(Encrypted::new(title)))
        .set(Post::body, Some(Encrypted::new(body)))
        .create()
        .on(db)
        .await
        .unwrap()
}
async fn new_book(db: &Db, name: &str) -> Book {
    Book::new()
        .set(Book::name, Some(Encrypted::new(name)))
        .create()
        .on(db)
        .await
        .unwrap()
}

/// Rails `assert_encrypted_attribute` for the post title: the stored text is ciphertext that
/// decrypts to `expected`, before and after a reload.
async fn assert_title(db: &Db, post: &Post, expected: &str) {
    assert_eq!(post.title.as_ref().unwrap().0, expected);
    let stored = PostDisk::find(Id::new(*post.id.get()))
        .on(db)
        .await
        .unwrap()
        .title
        .unwrap();
    assert_ne!(stored, expected);
    assert!(Encrypted::<Rand>::encrypted(&stored));
    assert_eq!(Encrypted::<Rand>::decrypt_text(&stored).unwrap(), expected);
    assert_eq!(
        Post::find(post.id).on(db).await.unwrap().title.unwrap().0,
        expected
    );
}

// ---- rows ------------------------------------------------------------------------------------

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_the_attribute_seamlessly_when_creating_and_updating_records(
) {
    on_both(|db| async move {
        let post = new_post(&db, TITLE, "take cover!").await;
        assert_title(&db, &post, TITLE).await;
        let post = post
            .change()
            .set(
                Post::title,
                Some(Encrypted::new("The Klingons are coming!")),
            )
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_title(&db, &post, "The Klingons are coming!").await;
        let post = post
            .change()
            .set(Post::title, Some(Encrypted::new("You sure?")))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_title(&db, &post, "You sure?").await;
        let post = post
            .change()
            .set(
                Post::title,
                Some(Encrypted::new("The Klingons are leaving!")),
            )
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_title(&db, &post, "The Klingons are leaving!").await;
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_attribute_is_not_accessible_with_the_wrong_key() {
    on_both(|db| async move {
        let post = new_post(&db, TITLE, "take cover!").await;
        // Regular attributes stay readable.
        let plain = PostDisk::find(Id::new(*post.id.get()))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(plain.tags_count, None);
        // The body under another key cannot be read.
        let wrong = PostWrongKey::find(Id::new(*post.id.get())).on(&db).await;
        assert!(wrong.is_err());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_swapping_key_providers_via_with_encryption_context() {
    on_both(|db| async move {
        let ctx = |password: &str| EncryptionContext::new().key_provider(derived(password));
        let post1 = with_encryption_context(ctx("one"), async {
            new_post(&db, "post1!", "first post!").await
        })
        .await;
        let post2 = with_encryption_context(ctx("two"), async {
            new_post(&db, "post2!", "second post!").await
        })
        .await;
        // Outside any context neither title can be read.
        assert!(Post::find(post1.id).on(&db).await.is_err());
        assert!(Post::find(post2.id).on(&db).await.is_err());
        with_encryption_context(ctx("one"), async {
            let post = Post::find(post1.id).on(&db).await.unwrap();
            assert_eq!(post.title.unwrap().0, "post1!");
            assert!(Post::find(post2.id).on(&db).await.is_err());
        })
        .await;
        with_encryption_context(ctx("two"), async {
            let post = Post::find(post2.id).on(&db).await.unwrap();
            assert_eq!(post.title.unwrap().0, "post2!");
            assert!(Post::find(post1.id).on(&db).await.is_err());
        })
        .await;
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_ignores_nil_values() {
    on_both(|db| async move {
        let book = Book::new()
            .set(Book::name, None)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert!(book.name.is_none());
        assert!(Book::find(book.id).on(&db).await.unwrap().name.is_none());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_ignores_empty_values() {
    on_both(|db| async move {
        let book = new_book(&db, "").await;
        assert_eq!(book.name.as_ref().unwrap().0, "");
        assert_eq!(
            Book::find(book.id).on(&db).await.unwrap().name.unwrap().0,
            ""
        );
    })
    .await;
}

fn states() -> Vec<String> {
    vec!["green".to_owned(), "red".to_owned()]
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_serialized_attributes() {
    on_both(|db| async move {
        let light = Light::new()
            .set(Light::state, Some(EncryptedSerialized::new(states())))
            .set(Light::long_state, Some(EncryptedSerialized::new(states())))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(light.state.as_ref().unwrap().0, states());
        let stored = LightDisk::find(Id::new(*light.id.get()))
            .on(&db)
            .await
            .unwrap()
            .state
            .unwrap();
        assert!(Encrypted::<Rand>::encrypted(&stored));
        let json = Encrypted::<Rand>::decrypt_text(&stored).unwrap();
        assert_eq!(
            serde_json::from_str::<Vec<String>>(&json).unwrap(),
            states()
        );
        let back = Light::find(light.id).on(&db).await.unwrap();
        assert_eq!(back.state.unwrap().0, states());
        assert_eq!(back.long_state.unwrap().0, states());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_serialized_attributes_where_encrypts_is_declared_first(
) {
    // Rust declares the encrypted type once (there is no `serialize`/`encrypts` order); the second
    // declaration here is the same shape under a deterministic scheme.
    on_both(|db| async move {
        let light = LightFirst::new()
            .set(LightFirst::state, Some(EncryptedSerialized::new(states())))
            .set(
                LightFirst::long_state,
                Some(EncryptedSerialized::new(states())),
            )
            .create()
            .on(&db)
            .await
            .unwrap();
        let stored = LightDisk::find(Id::new(*light.id.get()))
            .on(&db)
            .await
            .unwrap()
            .state
            .unwrap();
        assert!(Encrypted::<Det>::encrypted(&stored));
        let json = Encrypted::<Det>::decrypt_text(&stored).unwrap();
        assert_eq!(
            serde_json::from_str::<Vec<String>>(&json).unwrap(),
            states()
        );
        assert_eq!(
            LightFirst::find(light.id)
                .on(&db)
                .await
                .unwrap()
                .state
                .unwrap()
                .0,
            states()
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_store_attributes_with_accessors() {
    on_both(|db| async move {
        let light = LightWithStore::new()
            .set(
                LightWithStore::state,
                Some(EncryptedSerialized::new(Colors {
                    color: "red".to_owned(),
                })),
            )
            .set(
                LightWithStore::long_state,
                Some(EncryptedSerialized::new(states())),
            )
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(light.state.as_ref().unwrap().0.color, "red");
        let stored = LightDisk::find(Id::new(*light.id.get()))
            .on(&db)
            .await
            .unwrap()
            .state
            .unwrap();
        let json = Encrypted::<Rand>::decrypt_text(&stored).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&json).unwrap(),
            serde_json::json!({ "color": "red" })
        );
        let back = LightWithStore::find(light.id).on(&db).await.unwrap();
        assert_eq!(back.state.unwrap().0.color, "red");
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_configure_a_custom_key_provider_on_a_per_record_class_basis_through_the_key_provider_option(
) {
    on_both(|db| async move {
        let post = new_post(&db, TITLE, "take cover!").await;
        let stored = PostDisk::find(Id::new(*post.id.get()))
            .on(&db)
            .await
            .unwrap()
            .body
            .unwrap();
        assert_eq!(
            Encrypted::<BodyOwn>::decrypt_text(&stored).unwrap(),
            "take cover!"
        );
        // The configured keys cannot read what the class provider wrote.
        assert!(Encrypted::<Rand>::decrypt_text(&stored).is_err());
        assert_eq!(
            Post::find(post.id).on(&db).await.unwrap().body.unwrap().0,
            "take cover!"
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_configure_a_custom_key_on_a_per_record_class_basis_through_the_key_option(
) {
    on_both(|db| async move {
        let author = AuthorWithKey::new()
            .set(AuthorWithKey::name, Some(Encrypted::new("Stephen King")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let stored = AuthorDisk::find(Id::new(*author.id.get()))
            .on(&db)
            .await
            .unwrap()
            .name
            .unwrap();
        assert_eq!(
            Encrypted::<AuthorOwn>::decrypt_text(&stored).unwrap(),
            "Stephen King"
        );
        assert!(Encrypted::<Rand>::decrypt_text(&stored).is_err());
        assert_eq!(
            AuthorWithKey::find(author.id)
                .on(&db)
                .await
                .unwrap()
                .name
                .unwrap()
                .0,
            "Stephen King"
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_multiple_attributes_with_different_options_at_the_same_time(
) {
    on_both(|db| async move {
        let post = new_post(&db, TITLE, BODY).await;
        assert_title(&db, &post, TITLE).await;
        let stored = PostDisk::find(Id::new(*post.id.get()))
            .on(&db)
            .await
            .unwrap()
            .body
            .unwrap();
        assert_ne!(stored, BODY);
        assert_eq!(Encrypted::<BodyOwn>::decrypt_text(&stored).unwrap(), BODY);
        assert_eq!(
            Post::find(post.id).on(&db).await.unwrap().body.unwrap().0,
            BODY
        );
    })
    .await;
}

#[test]
fn encryption__encryptable_record__test_encrypted_attributes_returns_the_list_of_encrypted_attributes_in_a_model_each_record_class_holds_their_own_list(
) {
    let mut post = Post::encrypted_attributes();
    post.sort_unstable();
    assert_eq!(post, vec!["body", "title"]);
    assert_ne!(Author::encrypted_attributes(), Post::encrypted_attributes());
    assert_eq!(Author::encrypted_attributes(), vec!["name"]);
}

#[test]
fn encryption__encryptable_record__test_deterministic_encrypted_attributes_returns_the_list_of_deterministic_encrypted_attributes_in_a_model_each_record_class_holds_their_own_list(
) {
    assert_eq!(Book::deterministic_encrypted_attributes(), vec!["name"]);
    assert_ne!(
        Post::deterministic_encrypted_attributes(),
        Book::deterministic_encrypted_attributes()
    );
}

#[tokio::test]
async fn encryption__encryptable_record__test_by_default_encryption_is_not_deterministic() {
    on_both(|db| async move {
        let one = new_post(&db, "the same title", "some body").await;
        let two = new_post(&db, "the same title", "some body").await;
        assert_ne!(one.ciphertext_for("title"), two.ciphertext_for("title"));
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_deterministic_attributes_can_be_searched_with_active_record_queries(
) {
    on_both(|db| async move {
        new_book(&db, "Dune").await;
        let found = Book::filter(Book::name.eq(Encrypted::new("Dune")))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        assert!(Book::filter(Book::name.eq(Encrypted::new("not Dune")))
            .first()
            .on(&db)
            .await
            .unwrap()
            .is_none());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_deterministic_attributes_can_be_created_by_passing_deterministic_true(
) {
    on_both(|db| async move {
        let one = new_book(&db, "Dune").await;
        let two = new_book(&db, "Dune").await;
        assert!(one.ciphertext_for("name").is_some());
        assert_eq!(one.ciphertext_for("name"), two.ciphertext_for("name"));
    })
    .await;
}

/// `Dune` under this suite's deterministic key, as Rails produces it (D1838): Ruby 3.3.6,
/// Rails 8.1.4.1, `primary_key "p"`, `deterministic_key "d"`, salt `"s"`, SHA-256,
/// `Encryptor.new.encrypt("Dune", key_provider: DerivedSecretKeyProvider.new("d", key_generator:
/// KeyGenerator.new(hash_digest_class: OpenSSL::Digest::SHA256)), cipher_options: {deterministic:
/// true})`.
const DUNE_CIPHERTEXT: &str =
    r#"{"p":"1jlstQ==","h":{"iv":"Npbtl+ORpmik5uLv","at":"Jh0rj3Kk2QgPeC9u3Enz6A=="}}"#;

#[tokio::test]
async fn encryption__encryptable_record__test_deterministic_ciphertexts_remain_constant() {
    on_both(|db| async move {
        let book = BookDisk::new()
            .set(BookDisk::name, Some(DUNE_CIPHERTEXT.to_owned()))
            .create()
            .on(&db)
            .await
            .unwrap();
        let book = Book::find(Id::new(*book.id.get())).on(&db).await.unwrap();
        assert_eq!(book.name.unwrap().0, "Dune");
        // And writing it again produces the same text.
        let again = new_book(&db, "Dune").await;
        assert_eq!(
            again.ciphertext_for("name").as_deref(),
            Some(DUNE_CIPHERTEXT)
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_encryption_errors_when_saving_records_will_raise_the_error_and_don_t_save_anything(
) {
    on_both(|db| async move {
        let before = BookFailing::count().on(&db).await.unwrap();
        let saved = BookFailing::new()
            .set(BookFailing::name, Some(Encrypted::new("Dune")))
            .create()
            .on(&db)
            .await;
        assert!(saved.is_err());
        assert_eq!(BookFailing::count().on(&db).await.unwrap(), before);
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_work_with_pre_encryption_nil_values() {
    on_both(|db| async move {
        let book = without_encryption(async {
            Book::new()
                .set(Book::name, None)
                .create()
                .on(&db)
                .await
                .unwrap()
        })
        .await;
        assert!(book.name.is_none());
        assert!(BookLenient::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap()
            .name
            .is_none());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_work_with_pre_encryption_empty_values() {
    on_both(|db| async move {
        let book = without_encryption(async {
            Book::new()
                .set(Book::name, Some(Encrypted::new("")))
                .create()
                .on(&db)
                .await
                .unwrap()
        })
        .await;
        assert_eq!(book.name.as_ref().unwrap().0, "");
        let read = BookLenient::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(read.name.unwrap().0, "");
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_by_default_it_s_case_sensitive() {
    on_both(|db| async move {
        new_book(&db, "Dune").await;
        let find = |name: &'static str| {
            let db = db.clone();
            async move {
                Book::filter(Book::name.eq(Encrypted::new(name)))
                    .first()
                    .on(&db)
                    .await
                    .unwrap()
            }
        };
        assert!(find("Dune").await.is_some());
        assert!(find("dune").await.is_none());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_using_downcase_true_it_ignores_case_since_everything_will_be_downcase(
) {
    on_both(|db| async move {
        BookDowncase::new()
            .set(BookDowncase::name, Some(Encrypted::new("Dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
        for q in ["Dune", "dune", "DUNE"] {
            let found = BookDowncase::filter(BookDowncase::name.eq(Encrypted::new(q)))
                .first()
                .on(&db)
                .await
                .unwrap();
            assert!(found.is_some(), "{q}");
        }
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_downcase_true_it_creates_content_downcased() {
    on_both(|db| async move {
        let book = BookDowncase::new()
            .set(BookDowncase::name, Some(Encrypted::new("Dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let stored = BookDisk::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap()
            .name
            .unwrap();
        assert_eq!(Encrypted::<DetDown>::decrypt_text(&stored).unwrap(), "dune");
        let found = BookDowncase::filter(BookDowncase::name.eq(Encrypted::new("dune")))
            .first()
            .on(&db)
            .await
            .unwrap();
        assert!(found.is_some());
    })
    .await;
}

async fn new_ignoring_case(db: &Db, plain: &str) -> BookIgnoresCase {
    let (name, original_name) = Ignore::pair(plain);
    BookIgnoresCase::new()
        .set(BookIgnoresCase::name, Some(name))
        .set(BookIgnoresCase::original_name, Some(original_name))
        .create()
        .on(db)
        .await
        .unwrap()
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_it_ignores_case_in_queries_but_keep_it_when_reading_the_attribute(
) {
    on_both(|db| async move {
        new_ignoring_case(&db, "Dune").await;
        let book = BookIgnoresCase::filter(BookIgnoresCase::name.eq(Ignore::query("dune")))
            .first()
            .on(&db)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            Ignore::read(book.name.as_ref(), book.original_name.as_ref()).as_deref(),
            Some("Dune")
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_it_keeps_both_the_attribute_and_the_original_counterpart_encrypted(
) {
    on_both(|db| async move {
        let book = new_ignoring_case(&db, "Dune").await;
        let stored = BookDisk::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap();
        let (name, original) = (stored.name.unwrap(), stored.original_name.unwrap());
        assert!(!name.contains("Dune") && !original.contains("Dune"));
        assert!(Encrypted::<Folded>::encrypted(&name));
        assert!(Encrypted::<Original>::encrypted(&original));
        assert_eq!(Encrypted::<Folded>::decrypt_text(&name).unwrap(), "dune");
        assert_eq!(
            Encrypted::<Original>::decrypt_text(&original).unwrap(),
            "Dune"
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_it_lets_you_update_attributes_normally(
) {
    on_both(|db| async move {
        let book = new_ignoring_case(&db, "Dune").await;
        let (name, original_name) = Ignore::pair("Dune II");
        let book = book
            .change()
            .set(BookIgnoresCase::name, Some(name))
            .set(BookIgnoresCase::original_name, Some(original_name))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            Ignore::read(book.name.as_ref(), book.original_name.as_ref()).as_deref(),
            Some("Dune II")
        );
        let book = BookIgnoresCase::find(book.id).on(&db).await.unwrap();
        assert_eq!(
            Ignore::read(book.name.as_ref(), book.original_name.as_ref()).as_deref(),
            Some("Dune II")
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_it_returns_the_actual_value_when_not_encrypted(
) {
    on_both(|db| async move {
        let plain = BookDisk::new()
            .set(BookDisk::name, Some("Dune".to_owned()))
            .create()
            .on(&db)
            .await
            .unwrap();
        let book = BookIgnoresCaseLenient::find(Id::new(*plain.id.get()))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            IgnoreLenient::read(book.name.as_ref(), book.original_name.as_ref()).as_deref(),
            Some("Dune")
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_when_ignore_case_true_users_can_override_accessors_and_call_super(
) {
    on_both(|db| async move {
        let (name, original_name) = IgnoreLenient::pair("Dune");
        BookIgnoresCaseLenient::new()
            .set(BookIgnoresCaseLenient::name, Some(name))
            .set(BookIgnoresCaseLenient::original_name, Some(original_name))
            .create()
            .on(&db)
            .await
            .unwrap();
        let book = BookIgnoresCaseLenient::filter(
            BookIgnoresCaseLenient::name.eq(IgnoreLenient::query("dune")),
        )
        .first()
        .on(&db)
        .await
        .unwrap()
        .unwrap();
        assert_eq!(book.name_overridden(), "Dune-overridden");
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_reading_a_not_encrypted_value_will_raise_a_decryption_error_when_support_unencrypted_data_is_false(
) {
    on_both(|db| async move {
        let book = without_encryption(async {
            let (name, original_name) = Ignore::pair("dune");
            BookIgnoresCase::new()
                .set(BookIgnoresCase::name, Some(name))
                .set(BookIgnoresCase::original_name, Some(original_name))
                .create()
                .on(&db)
                .await
                .unwrap()
        })
        .await;
        assert!(BookIgnoresCase::find(book.id).on(&db).await.is_err());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_reading_a_not_encrypted_value_won_t_raise_a_decryption_error_when_support_unencrypted_data_is_true(
) {
    on_both(|db| async move {
        let author = without_encryption(async {
            AuthorLenient::new()
                .set(AuthorLenient::name, Some(Encrypted::new("Stephen King")))
                .create()
                .on(&db)
                .await
                .unwrap()
        })
        .await;
        let stored = AuthorDisk::find(Id::new(*author.id.get()))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(stored.name.as_deref(), Some("Stephen King"));
        let read = AuthorLenient::find(author.id).on(&db).await.unwrap();
        assert_eq!(read.name.unwrap().0, "Stephen King");
        // Strict keys refuse the same row.
        assert!(Author::find(Id::new(*author.id.get()))
            .on(&db)
            .await
            .is_err());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_track_previous_changes_properly_for_encrypted_attributes(
) {
    on_both(|db| async move {
        let book = new_book(&db, "Dune").await;
        // A change to another column leaves the encrypted one unchanged.
        let book = book
            .change()
            .set(Book::format, Some("paperback".to_owned()))
            .update_saved()
            .on(&db)
            .await
            .unwrap();
        assert!(book.saved_change_to(Book::name).is_none());
        let book = Clone::clone(&*book)
            .change()
            .set(Book::name, Some(Encrypted::new("A new title!")))
            .update_saved()
            .on(&db)
            .await
            .unwrap();
        assert!(book.saved_change_to(Book::name).is_some());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_support_encrypted_attributes_defined_on_columns_with_default_values(
) {
    on_both(|db| async move {
        let book = BookWithDefault::new().create().on(&db).await.unwrap();
        assert_eq!(book.name.as_ref().unwrap().0, "<untitled>");
        let stored = BookDisk::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap()
            .name
            .unwrap();
        assert_ne!(stored, "<untitled>");
        assert!(Encrypted::<DetDefault>::encrypted(&stored));
        assert_eq!(
            Encrypted::<DetDefault>::decrypt_text(&stored).unwrap(),
            "<untitled>"
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_loading_records_with_encrypted_attributes_defined_on_columns_with_default_values(
) {
    on_both(|db| async move {
        raw::execute("INSERT INTO er_record_defaults (format) VALUES ('ebook')")
            .run()
            .on(&db)
            .await
            .unwrap();
        let book = DefaultedBook::all().on(&db).await.unwrap().remove(0);
        assert_eq!(book.name.unwrap().0, "<untitled>");
        assert_eq!(book.format.as_deref(), Some("ebook"));
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_supports_decrypting_data_encrypted_non_deterministically_with_sha1_when_digest_class_is_sha256(
) {
    // The older digest is SHA-512 here (SHA-1 is not offered); the shape is the row's: data
    // written under keys derived with the old digest is read through the scheme's `previous`.
    on_both(|db| async move {
        let post = PostOldDigest::new()
            .set(PostOldDigest::title, Some(Encrypted::new("Post 1")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let read = PostNewDigest::find(Id::new(*post.id.get()))
            .on(&db)
            .await
            .unwrap();
        assert_eq!(read.title.unwrap().0, "Post 1");
        // Rewriting goes through the current digest and still reads back.
        let again = PostNewDigest::new()
            .set(PostNewDigest::title, Some(Encrypted::new("Post 2")))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            PostNewDigest::find(again.id)
                .on(&db)
                .await
                .unwrap()
                .title
                .unwrap()
                .0,
            "Post 2"
        );
        // The old digest alone cannot read the new one.
        assert!(PostOldDigest::find(Id::new(*again.id.get()))
            .on(&db)
            .await
            .is_err());
    })
    .await;
}

#[test]
fn encryption__encryptable_record__test_encryption_schemes_are_resolved_when_used_not_when_declared(
) {
    // A scheme is a type: its keys are resolved at first use. With unencrypted data supported and
    // no declared `previous`, a read tries exactly one earlier scheme (clear text).
    assert_eq!(Encrypted::<RandLenient>::previous_scheme_count(), 1);
    assert_eq!(Encrypted::<Rand>::previous_scheme_count(), 0);
    assert_eq!(Encrypted::<NewDigest>::previous_scheme_count(), 1);
}

#[tokio::test]
async fn encryption__encryptable_record__test_binary_data_can_be_encrypted() {
    on_both(|db| async move {
        let all_bytes: Vec<u8> = (0..=255).collect();
        let book = BookBinary::new()
            .set(
                BookBinary::logo,
                Some(EncryptedBytes::new(all_bytes.clone())),
            )
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(book.logo.as_ref().unwrap().0, all_bytes);
        assert_eq!(
            BookBinary::find(book.id)
                .on(&db)
                .await
                .unwrap()
                .logo
                .unwrap()
                .0,
            all_bytes
        );
        let none = BookBinary::new()
            .set(BookBinary::logo, None)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert!(BookBinary::find(none.id)
            .on(&db)
            .await
            .unwrap()
            .logo
            .is_none());
        let empty = BookBinary::new()
            .set(BookBinary::logo, Some(EncryptedBytes::new(Vec::new())))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            BookBinary::find(empty.id)
                .on(&db)
                .await
                .unwrap()
                .logo
                .unwrap()
                .0,
            Vec::<u8>::new()
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_binary_data_can_be_encrypted_uncompressed() {
    on_both(|db| async move {
        let low: Vec<u8> = (0..128).collect();
        let high: Vec<u8> = (128..=255).collect();
        for bytes in [low, high] {
            let book = BookBinary::new()
                .set(BookBinary::logo, Some(EncryptedBytes::new(bytes.clone())))
                .create()
                .on(&db)
                .await
                .unwrap();
            let stored = BookDisk::find(Id::new(*book.id.get()))
                .on(&db)
                .await
                .unwrap()
                .logo
                .unwrap();
            assert_ne!(stored, bytes);
            assert!(
                EncryptedBytes::<Rand>::ciphertext_for(&bytes)
                    .unwrap()
                    .len()
                    > bytes.len()
            );
            assert_eq!(
                BookBinary::find(book.id)
                    .on(&db)
                    .await
                    .unwrap()
                    .logo
                    .unwrap()
                    .0,
                bytes
            );
        }
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_serialized_binary_data_can_be_encrypted() {
    on_both(|db| async move {
        let json_bytes: Vec<String> = (32u8..127).map(|b| char::from(b).to_string()).collect();
        let book = BookSerializedBinary::new()
            .set(
                BookSerializedBinary::logo,
                Some(EncryptedJson::new(json_bytes.clone())),
            )
            .create()
            .on(&db)
            .await
            .unwrap();
        let stored = BookDisk::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap()
            .logo
            .unwrap();
        assert!(!stored.is_empty());
        assert!(!String::from_utf8_lossy(&stored).contains("\"a\""));
        assert_eq!(
            BookSerializedBinary::find(book.id)
                .on(&db)
                .await
                .unwrap()
                .logo
                .unwrap()
                .0,
            json_bytes
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_can_compress_data_with_custom_compressor() {
    on_both(|db| async move {
        let name = "a".repeat(141);
        let book = BookCompressed::new()
            .set(BookCompressed::name, Some(Encrypted::new(name.clone())))
            .create()
            .on(&db)
            .await
            .unwrap();
        let read = BookCompressed::find(book.id).on(&db).await.unwrap();
        assert!(read.name.unwrap().0.starts_with("[compressed]"));
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_normalized_data() {
    on_both(|db| async move {
        let book = BookNormalized::new()
            .set(BookNormalized::name, Some(Encrypted::new("Book")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let stored = BookDisk::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap()
            .name
            .unwrap();
        assert!(Encrypted::<Det>::encrypted(&stored));
        assert_eq!(Encrypted::<Det>::decrypt_text(&stored).unwrap(), "book");
        assert_eq!(
            BookNormalized::find(book.id)
                .on(&db)
                .await
                .unwrap()
                .name
                .unwrap()
                .0,
            "book"
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record__test_encrypts_attribute_data() {
    on_both(|db| async move {
        let date = NaiveDate::from_ymd_opt(2024, 1, 1).unwrap();
        let book = BookDated::new()
            .set(BookDated::name, Some(EncryptedSerialized::new(date)))
            .create()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(book.name.as_ref().unwrap().0, date);
        let stored = BookDisk::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap()
            .name
            .unwrap();
        assert!(Encrypted::<Rand>::encrypted(&stored));
        assert_eq!(
            serde_json::from_str::<NaiveDate>(&Encrypted::<Rand>::decrypt_text(&stored).unwrap())
                .unwrap(),
            date
        );
        assert_eq!(
            BookDated::find(book.id)
                .on(&db)
                .await
                .unwrap()
                .name
                .unwrap()
                .0,
            date
        );
    })
    .await;
}

/// Rails `Marshal.load(Marshal.dump(book)) == book`: here the record's encrypted attributes go
/// through serde, stay ciphertext in the dump, and decrypt again on load (coordinator ruling,
/// D980).
#[test]
fn encryption__encryptable_record__test_can_dump_and_load_records_that_use_encryption() {
    #[derive(serde::Serialize, serde::Deserialize, Debug, PartialEq)]
    struct Dumped {
        id: i64,
        name: Encrypted<Det>,
        body: Option<Encrypted<Rand>>,
    }
    let book = Dumped {
        id: 1,
        name: Encrypted::new("Dune"),
        body: Some(Encrypted::new("a long body")),
    };
    let dump = serde_json::to_string(&book).unwrap();
    assert!(!dump.contains("Dune") && !dump.contains("a long body"));
    assert!(Encrypted::<Det>::encrypted(
        serde_json::from_str::<serde_json::Value>(&dump).unwrap()["name"]
            .as_str()
            .unwrap()
    ));
    assert_eq!(serde_json::from_str::<Dumped>(&dump).unwrap(), book);
    // A dump whose ciphertext was tampered with does not load.
    let broken = dump.replacen("\"name\":\"", "\"name\":\"x", 1);
    assert!(serde_json::from_str::<Dumped>(&broken).is_err());
}

#[test]
fn encryption__encryptable_record__test_type_method_returns_cast_type() {
    // Rails returns the underlying cast type (`:string`/`:text`), not the encryptor. The typed
    // equivalent is the column's declared logical type; loco-orm has a single `Text`.
    use loco_orm::types::LogicalType;
    let name = Book::column_named("name").expect("name column");
    let body = Post::column_named("body").expect("body column");
    assert_eq!(name.info().logical, LogicalType::Text);
    assert_eq!(body.info().logical, LogicalType::Text);
    assert!(name.info().encryption.is_some());
    assert!(body.info().encryption.is_some());
}
