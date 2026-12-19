//! Uniqueness validation on encrypted columns and fixtures that encrypt on load (D1303).
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::error::ErrorKind;
use loco_orm::fixtures::Fixtures;
use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

static KEYS: OnceLock<Encryptor> = OnceLock::new();
fn keys() -> &'static Encryptor {
    KEYS.get_or_init(|| {
        let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "primary-secret",
            "deterministic_key": "det-secret",
            "key_derivation_salt": "salt",
            "support_unencrypted_data": true,
        }))
        .unwrap();
        Encryptor::new(&cfg).unwrap()
    })
}

/// `encrypts :name, deterministic: true, downcase: true`.
pub struct DetDown;
impl Scheme for DetDown {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
/// `encrypts :name, deterministic: true, support_unencrypted_data: false`.
pub struct StrictDet;
impl Scheme for StrictDet {
    const DETERMINISTIC: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(false);
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
pub struct Random;
impl Scheme for Random {
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table_name = "uq_books")]
pub struct Book {
    pub id: Id<Book>,
    #[validate(uniqueness)]
    pub name: Option<Encrypted<DetDown>>,
}

#[model(table_name = "uq_books")]
pub struct StrictBook {
    pub id: Id<StrictBook>,
    pub name: Option<Encrypted<StrictDet>>,
}

#[model(table_name = "uq_books")]
pub struct PlainBook {
    pub id: Id<PlainBook>,
    pub name: Option<String>,
}

#[model(table_name = "uq_fixture_books")]
pub struct FxBook {
    pub id: Id<FxBook>,
    pub name: Option<Encrypted<DetDown>>,
    pub metadata: Option<Encrypted<Random>>,
}

#[model(table_name = "uq_fixture_books")]
pub struct FxOnDisk {
    pub id: Id<FxOnDisk>,
    pub name: Option<String>,
    pub metadata: Option<String>,
}

async fn db() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    for sql in [
        "CREATE TABLE uq_books (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT)",
        "CREATE TABLE uq_fixture_books (id INTEGER PRIMARY KEY, name TEXT, metadata TEXT)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    db
}

#[tokio::test]
async fn uniqueness_holds_on_a_deterministic_encrypted_column() {
    let db = db().await;
    Book::new()
        .set(Book::name, Some(Encrypted::new("dune")))
        .create()
        .on(&db)
        .await
        .unwrap();
    let again = Book::new()
        .set(Book::name, Some(Encrypted::new("dune")))
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert!(again
        .validation()
        .is_some_and(|v| v.has_kind(Book::name, &ErrorKind::Taken)));
    // `downcase: true` folds case before encrypting, so DUNE is the same value.
    let upper = Book::new()
        .set(Book::name, Some(Encrypted::new("DUNE")))
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert!(upper.validation().is_some());
}

#[tokio::test]
async fn a_duplicate_reports_one_error_not_one_per_scheme() {
    let db = db().await;
    Book::new()
        .set(Book::name, Some(Encrypted::new("dune")))
        .create()
        .on(&db)
        .await
        .unwrap();
    let e = Book::new()
        .set(Book::name, Some(Encrypted::new("dune")))
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert_eq!(e.validation().unwrap().details().count(), 1);
}

#[tokio::test]
async fn an_attribute_can_opt_out_of_unencrypted_data() {
    let db = db().await;
    PlainBook::new()
        .set(PlainBook::name, Some("dune".into()))
        .create()
        .on(&db)
        .await
        .unwrap();
    // The default scheme set accepts the plaintext row; `StrictDet` refuses to read it.
    assert!(Book::all().on(&db).await.is_ok());
    assert!(StrictBook::all().on(&db).await.is_err());
    // Writing "dune" through the strict attribute does not collide with the plaintext row
    // (Rails: `assert_nothing_raised`).
    StrictBook::new()
        .set(StrictBook::name, Some(Encrypted::new("dune")))
        .create()
        .on(&db)
        .await
        .unwrap();
}

const BOOKS: &str = "
rfr:
  name: Ruby for Rails
pickaxe:
  name: Programming Ruby
  metadata:
    pages: 448
    edition: 4
";

#[tokio::test]
async fn fixtures_encrypt_on_load() {
    let db = db().await;
    let fx = Fixtures::new()
        .table::<FxBook>(BOOKS)
        .unwrap()
        .encrypted::<DetDown>(FxBook::name)
        .encrypted::<Random>(FxBook::metadata);
    let tx = db.begin().await.unwrap();
    fx.load().on(&tx).await.unwrap();

    // On disk: ciphertext only.
    let disk = FxOnDisk::all().on(&tx).await.unwrap();
    assert_eq!(disk.len(), 2);
    for row in &disk {
        assert!(row.name.as_deref().unwrap().starts_with('{'), "{row:?}");
    }

    // Read back: plaintext; `downcase: true` stored it lowercase.
    let rfr: FxBook = fx.get("rfr").on(&tx).await.unwrap();
    assert_eq!(rfr.name.unwrap().0, "ruby for rails");
    // A deterministic column answers an equality filter built from the plaintext.
    let hit = FxBook::filter(FxBook::name.eq(Encrypted::<DetDown>::new("Ruby for Rails")))
        .all()
        .on(&tx)
        .await
        .unwrap();
    assert_eq!(hit.len(), 1);

    // JSON values are written as JSON text, then encrypted.
    let pick: FxBook = fx.get("pickaxe").on(&tx).await.unwrap();
    let json: serde_json::Value = serde_json::from_str(&pick.metadata.unwrap().0).unwrap();
    assert_eq!(json, serde_json::json!({"pages": 448, "edition": 4}));
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("encryption_unique_fixtures: ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    for sql in [
        "DROP TABLE IF EXISTS uq_books",
        "DROP TABLE IF EXISTS uq_fixture_books",
        "CREATE TABLE uq_books (id BIGSERIAL PRIMARY KEY, name TEXT)",
        "CREATE TABLE uq_fixture_books (id BIGINT PRIMARY KEY, name TEXT, metadata TEXT)",
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
    Book::new()
        .set(Book::name, Some(Encrypted::new("dune")))
        .create()
        .on(&db)
        .await
        .unwrap();
    let dup = Book::new()
        .set(Book::name, Some(Encrypted::new("DUNE")))
        .create()
        .on(&db)
        .await
        .unwrap_err();
    assert!(dup
        .validation()
        .is_some_and(|v| v.has_kind(Book::name, &ErrorKind::Taken)));

    let fx = Fixtures::new()
        .table::<FxBook>(BOOKS)
        .unwrap()
        .encrypted::<DetDown>(FxBook::name)
        .encrypted::<Random>(FxBook::metadata);
    let tx = db.begin().await.unwrap();
    fx.load().on(&tx).await.unwrap();
    let rfr: FxBook = fx.get("rfr").on(&tx).await.unwrap();
    assert_eq!(rfr.name.unwrap().0, "ruby for rails");
    let hit = FxBook::filter(FxBook::name.eq(Encrypted::<DetDown>::new("RUBY FOR RAILS")))
        .all()
        .on(&tx)
        .await
        .unwrap();
    assert_eq!(hit.len(), 1);
    drop(tx);
    for sql in ["DROP TABLE uq_books", "DROP TABLE uq_fixture_books"] {
        raw::execute(sql).run().on(&db).await.unwrap();
    }
}
