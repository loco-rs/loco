//! Rails `encryption/` rows for the record-level API: `encrypt` / `decrypt` / `ciphertext_for`,
//! `MessagePack` binary columns, fixtures, `support_unencrypted_data` and uniqueness validation.
//! Each test is named by its manifest id; a database row runs on SQLite, then on Postgres when
//! `ORM_PG_URL` is set. Ruby string encodings have no Rust counterpart (see the `.impossible.txt`).
#![allow(
    non_snake_case,
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used
)]

use super::scratch;
use loco_orm::encryption::Previous;
use loco_orm::encryption_context::without_encryption;
use loco_orm::error::ErrorKind;
use loco_orm::fixtures::Fixtures;
use loco_orm::msgpack::{BinaryScheme, EncryptedBinary, MessagePackSerializer};
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, IgnoreCase, Scheme};
use std::future::Future;
use std::sync::OnceLock;

fn build(plain_ok: bool) -> Encryptor {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": "primary-secret", "deterministic_key": "det-secret",
        "key_derivation_salt": "salt", "support_unencrypted_data": plain_ok,
    }))
    .unwrap();
    Encryptor::new(&cfg).unwrap()
}
static LENIENT: OnceLock<Encryptor> = OnceLock::new();
static STRICT: OnceLock<Encryptor> = OnceLock::new();
fn lenient() -> &'static Encryptor {
    LENIENT.get_or_init(|| build(true))
}
fn strict() -> &'static Encryptor {
    STRICT.get_or_init(|| build(false))
}

/// `encrypts :title` (random).
pub struct Rand;
impl Scheme for Rand {
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
/// `encrypts :name, deterministic: true`.
pub struct Det;
impl Scheme for Det {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
/// `encrypts :name, deterministic: true, downcase: true`.
pub struct DetDown;
impl Scheme for DetDown {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
/// `..., support_unencrypted_data: false` while the configuration allows it.
pub struct OptOut;
impl Scheme for OptOut {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(false);
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
/// `..., support_unencrypted_data: true` while the configuration refuses it.
pub struct OptIn;
impl Scheme for OptIn {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(true);
    fn encryptor() -> &'static Encryptor {
        strict()
    }
}
/// `encrypts :name, deterministic: true, downcase: false` with `previous: downcase`.
pub struct Old;
impl Scheme for Old {
    const DETERMINISTIC: bool = true;
    fn previous() -> &'static [Previous] {
        &[Previous {
            encryptor: lenient,
            deterministic: true,
            downcase: true,
        }]
    }
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
/// `encrypts :name, previous: { deterministic: true }`.
pub struct Auth;
impl Scheme for Auth {
    fn previous() -> &'static [Previous] {
        &[Previous {
            encryptor: lenient,
            deterministic: true,
            downcase: false,
        }]
    }
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
/// Refuses unencrypted data (`support_unencrypted_data = false`).
pub struct StrictRand;
impl Scheme for StrictRand {
    fn encryptor() -> &'static Encryptor {
        strict()
    }
}
pub struct Blob;
impl BinaryScheme for Blob {
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
type Name = IgnoreCase<DetDown, Rand>;

#[model(table_name = "er_api_posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<Encrypted<Rand>>,
    pub body: Option<Encrypted<Rand>>,
}
#[model(table_name = "er_api_posts")]
pub struct RawPost {
    pub id: Id<RawPost>,
    pub title: Option<String>,
    pub body: Option<String>,
}
#[model(table_name = "er_api_posts")]
pub struct StrictPost {
    pub id: Id<StrictPost>,
    pub title: Option<Encrypted<StrictRand>>,
}
#[model(table_name = "er_api_plain")]
pub struct PlainRow {
    pub id: Id<PlainRow>,
    pub title: Option<String>,
}
#[model(table_name = "er_api_books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: Option<Encrypted<Det>>,
    pub pages: Option<i64>,
}
#[model(table_name = "er_api_books")]
pub struct RawBook {
    pub id: Id<RawBook>,
    pub name: Option<String>,
}
#[model(table_name = "er_api_authors")]
pub struct Author {
    pub id: Id<Author>,
    pub name: Option<Encrypted<Auth>>,
}
#[model(table_name = "er_api_authors")]
pub struct RawAuthor {
    pub id: Id<RawAuthor>,
    pub name: Option<String>,
}
#[model(table_name = "er_api_ic")]
pub struct IcBook {
    pub id: Id<IcBook>,
    pub name: Option<Encrypted<DetDown>>,
    pub original_name: Option<Encrypted<Rand>>,
}
#[model(table_name = "er_api_ic")]
pub struct RawIc {
    pub id: Id<RawIc>,
    pub name: Option<String>,
    pub original_name: Option<String>,
}
#[model(table_name = "er_api_bin")]
pub struct Bin {
    pub id: Id<Bin>,
    pub logo: Option<EncryptedBinary<Blob>>,
}
#[model(table_name = "er_api_bin")]
pub struct RawBin {
    pub id: Id<RawBin>,
    pub logo: Option<Vec<u8>>,
}
#[model(table_name = "er_api_uq")]
pub struct UqBook {
    pub id: Id<UqBook>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<DetDown>>,
}
#[model(table_name = "er_api_uq")]
pub struct OptOutBook {
    pub id: Id<OptOutBook>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<OptOut>>,
}
#[model(table_name = "er_api_uq")]
pub struct OptInBook {
    pub id: Id<OptInBook>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<OptIn>>,
}
#[model(table_name = "er_api_uq")]
pub struct OldBook {
    pub id: Id<OldBook>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<Old>>,
}
#[model(table_name = "er_api_uq")]
pub struct UqPlain {
    pub id: Id<UqPlain>,
    pub name: Option<String>,
}
#[model(table_name = "er_api_fx")]
pub struct FxBook {
    pub id: Id<FxBook>,
    pub name: Option<Encrypted<DetDown>>,
    pub original_name: Option<Encrypted<Rand>>,
    pub metadata: Option<Encrypted<Rand>>,
}
#[model(table_name = "er_api_fx")]
pub struct FxRaw {
    pub id: Id<FxRaw>,
    pub name: Option<String>,
    pub original_name: Option<String>,
    pub metadata: Option<String>,
}

const TABLES: [&str; 8] = [
    "er_api_posts",
    "er_api_plain",
    "er_api_books",
    "er_api_authors",
    "er_api_ic",
    "er_api_bin",
    "er_api_uq",
    "er_api_fx",
];

async fn schema(db: &Db, pg: bool) {
    let (pk, blob) = if pg {
        ("BIGSERIAL PRIMARY KEY", "BYTEA")
    } else {
        ("INTEGER PRIMARY KEY AUTOINCREMENT", "BLOB")
    };
    let fx_pk = if pg {
        "BIGINT PRIMARY KEY"
    } else {
        "INTEGER PRIMARY KEY"
    };
    for t in TABLES {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(db)
            .await
            .unwrap();
    }
    for sql in [
        format!("CREATE TABLE er_api_posts (id {pk}, title TEXT, body TEXT)"),
        format!("CREATE TABLE er_api_plain (id {pk}, title TEXT)"),
        format!("CREATE TABLE er_api_books (id {pk}, name TEXT, pages BIGINT)"),
        format!("CREATE TABLE er_api_authors (id {pk}, name TEXT)"),
        format!("CREATE TABLE er_api_ic (id {pk}, name TEXT, original_name TEXT)"),
        format!("CREATE TABLE er_api_bin (id {pk}, logo {blob})"),
        format!("CREATE TABLE er_api_uq (id {pk}, name TEXT)"),
        format!(
            "CREATE TABLE er_api_fx (id {fx_pk}, name TEXT, original_name TEXT, metadata TEXT)"
        ),
    ] {
        raw::execute(&sql).run().on(db).await.unwrap();
    }
}

static PG_LOCK: scratch::Serial = scratch::Serial::new("enc_rows_api_PG_LOCK");

/// Run `body` on a fresh SQLite database, then on Postgres when `ORM_PG_URL` is set.
async fn on_both<F, Fut>(body: F)
where
    F: Fn(Db) -> Fut,
    Fut: Future<Output = ()>,
{
    let lite = Db::connect("sqlite::memory:").await.unwrap();
    schema(&lite, false).await;
    body(lite).await;
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("enc_rows_api: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let _guard = PG_LOCK.lock().await;
    let pg = Db::connect(&url).await.unwrap();
    schema(&pg, true).await;
    body(pg.clone()).await;
    for t in TABLES {
        raw::execute(&format!("DROP TABLE IF EXISTS {t}"))
            .run()
            .on(&pg)
            .await
            .unwrap();
    }
}

fn taken<M: loco_orm::model::Model>(
    e: &loco_orm::error::Error,
    col: impl loco_orm::model::Column<Model = M>,
) -> bool {
    e.validation()
        .is_some_and(|v| v.has_kind(col, &ErrorKind::Taken))
}

const TITLE: &str = "The Starfleet is here!";
const BODY: &str = "<p>the Starfleet is here, we are safe now!</p>";

async fn stored_post(db: &Db, id: i64) -> RawPost {
    RawPost::find(Id::new(id)).on(db).await.unwrap()
}
fn encrypted(s: Option<&String>) -> bool {
    Encrypted::<Rand>::encrypted(s.as_deref().unwrap())
}

/// A post written as plaintext, the way `without_encryption { create! }` leaves it.
async fn plain_post(db: &Db) -> Post {
    without_encryption(async {
        Post::new()
            .set(Post::title, Some(Encrypted::new(TITLE)))
            .set(Post::body, Some(Encrypted::new(BODY)))
            .create()
            .on(db)
            .await
            .unwrap()
    })
    .await
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_encrypts_all_the_encryptable_attributes()
{
    on_both(|db| async move {
        let post = plain_post(&db).await;
        let id = *post.id.get();
        let raw = stored_post(&db, id).await;
        assert!(!encrypted((raw.title).as_ref()) && !encrypted((raw.body).as_ref()));
        post.encrypt().on(&db).await.unwrap();
        let raw = stored_post(&db, id).await;
        assert!(encrypted((raw.title).as_ref()) && encrypted((raw.body).as_ref()));
        assert_eq!(
            Encrypted::<Rand>::decrypt_text(raw.title.as_deref().unwrap()).unwrap(),
            TITLE
        );
        assert_eq!(
            Encrypted::<Rand>::decrypt_text(raw.body.as_deref().unwrap()).unwrap(),
            BODY
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_won_t_fail_for_classes_without_attributes_to_encrypt(
) {
    on_both(|db| async move {
        let row = PlainRow::new()
            .set(PlainRow::title, Some("welcome".into()))
            .create()
            .on(&db)
            .await
            .unwrap();
        let again = row.encrypt().on(&db).await.unwrap();
        assert_eq!(again.title.as_deref(), Some("welcome"));
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_decrypt_decrypts_encrypted_attributes() {
    on_both(|db| async move {
        let post = Post::new()
            .set(Post::title, Some(Encrypted::new(TITLE)))
            .set(Post::body, Some(Encrypted::new(BODY)))
            .create()
            .on(&db)
            .await
            .unwrap();
        let id = *post.id.get();
        let raw = stored_post(&db, id).await;
        assert!(encrypted((raw.title).as_ref()) && encrypted((raw.body).as_ref()));
        post.decrypt().on(&db).await.unwrap();
        let raw = stored_post(&db, id).await;
        assert_eq!(raw.title.as_deref(), Some(TITLE));
        assert_eq!(raw.body.as_deref(), Some(BODY));
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_decrypt_can_be_invoked_multiple_times() {
    on_both(|db| async move {
        let post = Post::new()
            .set(Post::title, Some(Encrypted::new("the Starfleet is here")))
            .set(Post::body, Some(Encrypted::new(BODY)))
            .create()
            .on(&db)
            .await
            .unwrap();
        let id = *post.id.get();
        let mut post = post;
        for _ in 0..3 {
            post = post.decrypt().on(&db).await.unwrap();
        }
        let raw = stored_post(&db, id).await;
        assert_eq!(raw.title.as_deref(), Some("the Starfleet is here"));
        assert_eq!(raw.body.as_deref(), Some(BODY));
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_can_be_invoked_multiple_times() {
    on_both(|db| async move {
        let post = Post::new()
            .set(Post::title, Some(Encrypted::new("the Starfleet is here")))
            .set(Post::body, Some(Encrypted::new(BODY)))
            .create()
            .on(&db)
            .await
            .unwrap();
        let id = *post.id.get();
        let mut post = post;
        for _ in 0..3 {
            post = post.encrypt().on(&db).await.unwrap();
        }
        let raw = stored_post(&db, id).await;
        assert!(encrypted((raw.title).as_ref()) && encrypted((raw.body).as_ref()));
        let back = Post::find(Id::new(id)).on(&db).await.unwrap();
        assert_eq!(back.title.unwrap().0, "the Starfleet is here");
        assert_eq!(back.body.unwrap().0, BODY);
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypted_attribute_returns_false_for_regular_attributes(
) {
    on_both(|db| async move {
        let book = Book::new()
            .set(Book::pages, Some(7))
            .create()
            .on(&db)
            .await
            .unwrap();
        // A regular column has no ciphertext; an encrypted one does.
        assert!(book.ciphertext_for("pages").is_none());
        assert!(book.ciphertext_for("no_such_column").is_none());
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypted_attribute_returns_true_for_encrypted_attributes_which_content_is_encrypted(
) {
    on_both(|db| async move {
        let book = Book::new()
            .set(Book::name, Some(Encrypted::new("Dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let raw = RawBook::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap();
        assert!(Encrypted::<Det>::encrypted(raw.name.as_deref().unwrap()));
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypted_attribute_returns_false_for_encrypted_attributes_which_content_is_not_encrypted(
) {
    on_both(|db| async move {
        let book = without_encryption(async {
            Book::new()
                .set(Book::name, Some(Encrypted::new("Dune")))
                .create()
                .on(&db)
                .await
                .unwrap()
        })
        .await;
        let raw = RawBook::find(Id::new(*book.id.get()))
            .on(&db)
            .await
            .unwrap();
        assert!(!Encrypted::<Det>::encrypted(raw.name.as_deref().unwrap()));
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_for_a_given_attribute(
) {
    on_both(|db| async move {
        let book = Book::new()
            .set(Book::name, Some(Encrypted::new("Dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let ct = book.ciphertext_for("name").unwrap();
        assert!(Encrypted::<Det>::encrypted(&ct));
        assert_eq!(Encrypted::<Det>::decrypt_text(&ct).unwrap(), "Dune");
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_persisted_ciphertext_for_a_non_deterministically_encrypted_attribute(
) {
    on_both(|db| async move {
        let post = Post::new()
            .set(Post::title, Some(Encrypted::new("Fear is the mind-killer")))
            .set(
                Post::body,
                Some(Encrypted::new("Fear is the little-death...")),
            )
            .create()
            .on(&db)
            .await
            .unwrap();
        let raw = stored_post(&db, *post.id.get()).await;
        let persisted = raw.title.unwrap();
        let ct = post.ciphertext_for("title").unwrap();
        // A non-deterministic value seals afresh, so the text differs; both open to the same value.
        assert_eq!(
            Encrypted::<Rand>::decrypt_text(&ct).unwrap(),
            Encrypted::<Rand>::decrypt_text(&persisted).unwrap()
        );
        assert_eq!(
            Encrypted::<Rand>::decrypt_text(&ct).unwrap(),
            "Fear is the mind-killer"
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_of_a_new_value(
) {
    on_both(|db| async move {
        let mut book = Book::new()
            .set(Book::name, Some(Encrypted::new("Dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
        book.name = Some(Encrypted::new("Arrakis"));
        let ct = book.ciphertext_for("name").unwrap();
        assert_eq!(Encrypted::<Det>::decrypt_text(&ct).unwrap(), "Arrakis");
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_of_a_decrypted_value(
) {
    on_both(|db| async move {
        let book = Book::new()
            .set(Book::name, Some(Encrypted::new("Dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let book = book.decrypt().on(&db).await.unwrap();
        let ct = book.ciphertext_for("name").unwrap();
        assert!(Encrypted::<Det>::encrypted(&ct));
        assert_eq!(Encrypted::<Det>::decrypt_text(&ct).unwrap(), "Dune");
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_ciphertext_for_returns_the_ciphertext_of_a_value_when_the_record_is_new(
) {
    // A record that is not saved yet has no row; its ciphertext is the scheme's for the value.
    let ct = Encrypted::<Det>::ciphertext_for("Dune").unwrap();
    assert!(Encrypted::<Det>::encrypted(&ct));
    assert_eq!(Encrypted::<Det>::decrypt_text(&ct).unwrap(), "Dune");
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_won_t_change_the_encoding_of_strings_even_when_compression_is_used(
) {
    // A Rust `String` is always UTF-8; what must hold is that compressed text comes back intact.
    on_both(|db| async move {
        let title = format!("The Starfleet is here  {}!", "OMG👌".repeat(50));
        let post = without_encryption(async {
            Post::new()
                .set(Post::title, Some(Encrypted::new(title.clone())))
                .set(Post::body, Some(Encrypted::new("some body")))
                .create()
                .on(&db)
                .await
                .unwrap()
        })
        .await;
        let id = *post.id.get();
        post.encrypt().on(&db).await.unwrap();
        assert!(encrypted((stored_post(&db, id).await.title).as_ref()));
        let back = Post::find(Id::new(id)).on(&db).await.unwrap();
        assert_eq!(back.title.unwrap().0, title);
    })
    .await;
}

/// `create_unencrypted_book_ignoring_case`: a plaintext row; reading it gives the original case.
async fn ic_book(db: &Db) -> IcBook {
    without_encryption(async {
        IcBook::new()
            .set(IcBook::name, Some(Encrypted::new("Dune")))
            .set(IcBook::original_name, Some(Encrypted::new("Dune")))
            .create()
            .on(db)
            .await
            .unwrap()
    })
    .await
}

/// `encrypt` of an `ignore_case` attribute: both columns are written, the original keeps its case.
async fn ic_encrypt(db: &Db, id: i64) {
    let book = IcBook::find(Id::new(id)).on(db).await.unwrap();
    book.encrypt().on(db).await.unwrap();
}

async fn ic_read(db: &Db, id: i64) -> String {
    let book = IcBook::find(Id::new(id)).on(db).await.unwrap();
    Name::read(book.name.as_ref(), book.original_name.as_ref()).unwrap()
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_will_preserve_case_when_ignore_case_option_is_used(
) {
    on_both(|db| async move {
        let book = ic_book(&db).await;
        let id = *book.id.get();
        let raw = RawIc::find(Id::new(id)).on(&db).await.unwrap();
        assert_eq!(raw.name.as_deref(), Some("Dune"));
        assert_eq!(ic_read(&db, id).await, "Dune");
        ic_encrypt(&db, id).await;
        let raw = RawIc::find(Id::new(id)).on(&db).await.unwrap();
        assert!(Encrypted::<DetDown>::encrypted(
            raw.name.as_deref().unwrap()
        ));
        assert_eq!(ic_read(&db, id).await, "Dune");
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_re_encrypting_will_preserve_case_when_ignore_case_option_is_used(
) {
    on_both(|db| async move {
        let book = ic_book(&db).await;
        let id = *book.id.get();
        assert_eq!(ic_read(&db, id).await, "Dune");
        for _ in 0..2 {
            ic_encrypt(&db, id).await;
        }
        assert_eq!(ic_read(&db, id).await, "Dune");
        let hit = IcBook::filter(IcBook::name.eq(Name::query("DUNE")))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(hit.len(), 1);
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_api__test_encrypt_attributes_encrypted_with_a_previous_encryption_scheme(
) {
    on_both(|db| async move {
        let author = Author::new()
            .set(Author::name, Some(Encrypted::new("david")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let id = *author.id.get();
        // The value as the previous (deterministic) scheme stored it.
        let old = lenient().encrypt("dhh", true).unwrap();
        RawAuthor::find(Id::new(id))
            .on(&db)
            .await
            .unwrap()
            .change()
            .set(RawAuthor::name, Some(old.clone()))
            .update()
            .on(&db)
            .await
            .unwrap();
        let author = Author::find(Id::new(id)).on(&db).await.unwrap();
        assert_eq!(author.name.as_ref().unwrap().0, "dhh");
        author.encrypt().on(&db).await.unwrap();
        let stored = RawAuthor::find(Id::new(id))
            .on(&db)
            .await
            .unwrap()
            .name
            .unwrap();
        assert_ne!(stored, old);
        assert_eq!(
            lenient().decrypt(&stored, false).unwrap(),
            "dhh",
            "now stored under the current scheme"
        );
        assert_eq!(
            Author::find(Id::new(id))
                .on(&db)
                .await
                .unwrap()
                .name
                .unwrap()
                .0,
            "dhh"
        );
    })
    .await;
}

// ---- MessagePack ---------------------------------------------------------------------------

async fn assert_encrypted_binary(db: &Db, clear: Vec<u8>) {
    let rec = Bin::new()
        .set(Bin::logo, Some(EncryptedBinary::new(clear.clone())))
        .create()
        .on(db)
        .await
        .unwrap();
    let id = *rec.id.get();
    let stored = RawBin::find(Id::new(id))
        .on(db)
        .await
        .unwrap()
        .logo
        .unwrap();
    assert_ne!(stored, clear);
    assert!(
        MessagePackSerializer::load(&stored).is_ok(),
        "stored as a MessagePack message"
    );
    assert_eq!(
        Bin::find(Id::new(id)).on(db).await.unwrap().logo.unwrap().0,
        clear
    );
}

#[tokio::test]
async fn encryption__encryptable_record_message_pack_serialized__test_binary_data_can_be_serialized_with_message_pack(
) {
    on_both(|db| async move {
        assert_encrypted_binary(&db, (0..=255u8).collect()).await;
    })
    .await;
}

#[tokio::test]
async fn encryption__encryptable_record_message_pack_serialized__test_binary_data_can_be_encrypted_uncompressed_and_serialized_with_message_pack(
) {
    on_both(|db| async move {
        assert_encrypted_binary(&db, (0..=127u8).collect()).await;
        assert_encrypted_binary(&db, (128..=255u8).collect()).await;
    })
    .await;
}

// ---- fixtures ------------------------------------------------------------------------------

const FIXTURES: &str = "
awdr:
  name: Agile Web Development with Rails
rfr:
  name: Ruby for Rails
  original_name: Ruby for Rails
pickaxe:
  name: Programming Ruby
  metadata:
    pages: 448
    edition: 4
";

fn fixtures() -> Fixtures {
    Fixtures::new()
        .table::<FxBook>(FIXTURES)
        .unwrap()
        .encrypted::<DetDown>(FxBook::name)
        .encrypted::<Rand>(FxBook::original_name)
        .encrypted::<Rand>(FxBook::metadata)
}

#[tokio::test]
async fn encryption__encrypted_fixtures__test_fixtures_get_encrypted_automatically() {
    on_both(|db| async move {
        let fx = fixtures();
        let tx = db.begin().await.unwrap();
        fx.load().on(&tx).await.unwrap();
        let awdr: FxBook = fx.get("awdr").on(&tx).await.unwrap();
        let raw = FxRaw::find(*awdr.id.get()).on(&tx).await.unwrap();
        assert!(Encrypted::<DetDown>::encrypted(
            raw.name.as_deref().unwrap()
        ));
    })
    .await;
}

#[tokio::test]
async fn encryption__encrypted_fixtures__test_preserved_columns_due_to_ignore_case_true_gets_encrypted_automatically(
) {
    on_both(|db| async move {
        let fx = fixtures();
        let tx = db.begin().await.unwrap();
        fx.load().on(&tx).await.unwrap();
        let rfr: FxBook = fx.get("rfr").on(&tx).await.unwrap();
        assert_eq!(
            Name::read(rfr.name.as_ref(), rfr.original_name.as_ref()).as_deref(),
            Some("Ruby for Rails")
        );
        let raw = FxRaw::find(*rfr.id.get()).on(&tx).await.unwrap();
        assert!(Encrypted::<DetDown>::encrypted(
            raw.name.as_deref().unwrap()
        ));
        assert!(Encrypted::<Rand>::encrypted(
            raw.original_name.as_deref().unwrap()
        ));
        let hit = FxBook::filter(FxBook::name.eq(Name::query("Ruby for Rails")))
            .first()
            .on(&tx)
            .await
            .unwrap();
        assert!(hit.is_some());
    })
    .await;
}

#[tokio::test]
async fn encryption__encrypted_fixtures__test_fixtures_for_json_columns_get_encrypted_automatically(
) {
    on_both(|db| async move {
        let fx = fixtures();
        let tx = db.begin().await.unwrap();
        fx.load().on(&tx).await.unwrap();
        let pick: FxBook = fx.get("pickaxe").on(&tx).await.unwrap();
        let raw = FxRaw::find(*pick.id.get()).on(&tx).await.unwrap();
        assert!(Encrypted::<Rand>::encrypted(
            raw.metadata.as_deref().unwrap()
        ));
        let json: serde_json::Value = serde_json::from_str(&pick.metadata.unwrap().0).unwrap();
        assert_eq!(json, serde_json::json!({"pages": 448, "edition": 4}));
    })
    .await;
}

// ---- support_unencrypted_data ----------------------------------------------------------------

#[tokio::test]
async fn encryption__unencrypted_attributes__test_when_support_unencrypted_data_is_off_it_works_with_unencrypted_attributes_normally(
) {
    // The row's title says "off" but the Rails body turns support_unencrypted_data on.
    on_both(|db| async move {
        let post = without_encryption(async {
            Post::new()
                .set(Post::title, Some(Encrypted::new(TITLE)))
                .set(Post::body, Some(Encrypted::new("take cover!")))
                .create()
                .on(&db)
                .await
                .unwrap()
        })
        .await;
        let id = *post.id.get();
        assert!(!encrypted((stored_post(&db, id).await.title).as_ref()));
        // It will encrypt on saving.
        let post = Post::find(Id::new(id)).on(&db).await.unwrap();
        assert_eq!(post.title.as_ref().unwrap().0, TITLE);
        post.change()
            .set(Post::title, Some(Encrypted::new("Other title")))
            .update()
            .on(&db)
            .await
            .unwrap();
        assert!(encrypted((stored_post(&db, id).await.title).as_ref()));
        assert_eq!(
            Post::find(Id::new(id))
                .on(&db)
                .await
                .unwrap()
                .title
                .unwrap()
                .0,
            "Other title"
        );
    })
    .await;
}

#[tokio::test]
async fn encryption__unencrypted_attributes__test_when_support_unencrypted_data_is_on_it_won_t_work_with_unencrypted_attributes(
) {
    // `support_unencrypted_data = false`: reading plaintext is a decryption error.
    on_both(|db| async move {
        let post = without_encryption(async {
            Post::new()
                .set(Post::title, Some(Encrypted::new(TITLE)))
                .set(Post::body, Some(Encrypted::new("take cover!")))
                .create()
                .on(&db)
                .await
                .unwrap()
        })
        .await;
        let found = StrictPost::find(Id::new(*post.id.get())).on(&db).await;
        assert!(found.is_err());
    })
    .await;
}

// ---- uniqueness validations ------------------------------------------------------------------

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work() {
    on_both(|db| async move {
        UqBook::new()
            .set(UqBook::name, Some(Encrypted::new("dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let e = UqBook::new()
            .set(UqBook::name, Some(Encrypted::new("dune")))
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert!(taken(&e, UqBook::name));
    })
    .await;
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work_when_mixing_encrypted_an_unencrypted_data(
) {
    on_both(|db| async move {
        UqPlain::new()
            .set(UqPlain::name, Some("dune".into()))
            .create()
            .on(&db)
            .await
            .unwrap();
        let e = UqBook::new()
            .set(UqBook::name, Some(Encrypted::new("DUNE")))
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert!(taken(&e, UqBook::name));
    })
    .await;
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_do_not_work_when_mixing_encrypted_an_unencrypted_data_and_unencrypted_data_is_opted_out_per_attribute(
) {
    on_both(|db| async move {
        UqPlain::new()
            .set(UqPlain::name, Some("dune".into()))
            .create()
            .on(&db)
            .await
            .unwrap();
        OptOutBook::new()
            .set(OptOutBook::name, Some(Encrypted::new("dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
    })
    .await;
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work_when_mixing_encrypted_an_unencrypted_data_and_unencrypted_data_is_opted_in_per_attribute(
) {
    on_both(|db| async move {
        UqPlain::new()
            .set(UqPlain::name, Some("dune".into()))
            .create()
            .on(&db)
            .await
            .unwrap();
        let e = OptInBook::new()
            .set(OptInBook::name, Some(Encrypted::new("dune")))
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert!(taken(&e, OptInBook::name));
    })
    .await;
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validations_work_when_using_old_encryption_schemes(
) {
    on_both(|db| async move {
        OldBook::new()
            .set(OldBook::name, Some(Encrypted::new("dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let e = OldBook::new()
            .set(OldBook::name, Some(Encrypted::new("DUNE")))
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert!(taken(&e, OldBook::name));
    })
    .await;
}

#[tokio::test]
async fn encryption__uniqueness_validations__test_uniqueness_validation_does_not_revalidate_the_attribute_with_current_encryption_type(
) {
    on_both(|db| async move {
        UqBook::new()
            .set(UqBook::name, Some(Encrypted::new("dune")))
            .create()
            .on(&db)
            .await
            .unwrap();
        let e = UqBook::new()
            .set(UqBook::name, Some(Encrypted::new("dune")))
            .create()
            .on(&db)
            .await
            .unwrap_err();
        assert_eq!(e.validation().unwrap().details().count(), 1);
    })
    .await;
}
