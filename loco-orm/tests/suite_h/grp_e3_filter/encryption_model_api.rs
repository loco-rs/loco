//! Model-level encryption API: listing encrypted attributes.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

static KEYS: OnceLock<Encryptor> = OnceLock::new();
fn keys() -> &'static Encryptor {
    KEYS.get_or_init(|| {
        let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "p", "deterministic_key": "d", "key_derivation_salt": "s", "support_unencrypted_data": true,
        }))
        .unwrap();
        Encryptor::new(&cfg).unwrap()
    })
}

pub struct Det;
impl Scheme for Det {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
pub struct Rand;
impl Scheme for Rand {
    const DETERMINISTIC: bool = false;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table_name = "api_people")]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
    pub email: Option<Encrypted<Det>>,
    pub note: Option<Encrypted<Rand>>,
}

#[test]
fn lists_encrypted_and_deterministic_attributes() {
    assert_eq!(Person::encrypted_attributes(), vec!["email", "note"]);
    assert_eq!(Person::deterministic_encrypted_attributes(), vec!["email"]);
    let name = Person::COLUMNS.iter().find(|c| c.name == "name").unwrap();
    assert!(name.encryption.is_none());
}

#[model(table_name = "api_secret")]
pub struct Plain {
    pub id: Id<Plain>,
    pub email: Option<String>,
}

#[model(table_name = "api_secret")]
pub struct Secret {
    pub id: Id<Secret>,
    pub email: Option<Encrypted<Det>>,
    pub note: Option<Encrypted<Rand>>,
}

#[tokio::test]
async fn encrypt_and_decrypt_rewrite_the_row() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE api_secret (id INTEGER PRIMARY KEY, email TEXT, note TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    rewrite_round_trip(&db).await;
}

#[tokio::test]
async fn encrypt_and_decrypt_rewrite_the_row_postgres() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS api_secret")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE api_secret (id BIGSERIAL PRIMARY KEY, email TEXT, note TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    rewrite_round_trip(&db).await;
    raw::execute("DROP TABLE api_secret")
        .run()
        .on(&db)
        .await
        .unwrap();
}

async fn rewrite_round_trip(db: &Db) {
    let db = db.clone();
    let draft = Secret::new()
        .set(Secret::email, Some(Encrypted::new("a@b.io")))
        .set(Secret::note, None);
    let held = draft.ciphertext_for(Secret::email);
    assert!(held.is_some());
    assert_eq!(draft.ciphertext_for(Secret::note), None);
    let rec = draft.create().on(&db).await.unwrap();
    let ct = rec.ciphertext_for("email").unwrap();
    assert!(Encrypted::<Det>::encrypted(&ct));
    assert_eq!(held, Some(ct.clone()));
    assert_eq!(rec.ciphertext_for("note"), None);
    assert_eq!(rec.ciphertext_for("id"), None);

    let id = *rec.id.get();
    let plain_of = |db: Db| async move {
        Plain::find(Id::new(id))
            .on(&db)
            .await
            .unwrap()
            .email
            .unwrap()
    };
    let clear = rec.decrypt().on(&db).await.unwrap();
    assert_eq!(clear.email.as_ref().unwrap().0, "a@b.io");
    assert_eq!(plain_of(db.clone()).await, "a@b.io");
    let sealed = clear.encrypt().on(&db).await.unwrap();
    assert_eq!(sealed.email.as_ref().unwrap().0, "a@b.io");
    assert!(Encrypted::<Det>::encrypted(&plain_of(db.clone()).await));
    // Twice over is the same as once (Rails: encrypt/decrypt can be invoked multiple times).
    let again = sealed
        .decrypt()
        .on(&db)
        .await
        .unwrap()
        .decrypt()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(plain_of(db.clone()).await, "a@b.io");
    assert_eq!(again.email.unwrap().0, "a@b.io");
}

#[model(table_name = "api_book")]
pub struct Book {
    pub id: Id<Book>,
    #[column(default)]
    pub name: Option<Encrypted<Det>>,
    pub format: Option<String>,
}

#[model(table_name = "api_book")]
pub struct RawBook {
    pub id: Id<RawBook>,
    pub name: Option<String>,
    pub format: Option<String>,
}

async fn nil_empty_default(db: &Db) {
    // nil and empty values round-trip (`test_ignores_nil_values`, `test_ignores_empty_values`).
    let nil = Book::new()
        .set(Book::name, None)
        .create()
        .on(db)
        .await
        .unwrap();
    assert!(Book::find(Id::new(*nil.id.get()))
        .on(db)
        .await
        .unwrap()
        .name
        .is_none());
    let empty = Book::new()
        .set(Book::name, Some(Encrypted::new("")))
        .create()
        .on(db)
        .await
        .unwrap();
    let back = Book::find(Id::new(*empty.id.get())).on(db).await.unwrap();
    assert_eq!(back.name.unwrap().0, "");
    // Pre-encryption nil and empty rows are read with `support_unencrypted_data`.
    raw::execute("INSERT INTO api_book (id, name) VALUES (100, NULL), (101, '')")
        .run()
        .on(db)
        .await
        .unwrap();
    assert!(Book::find(Id::new(100))
        .on(db)
        .await
        .unwrap()
        .name
        .is_none());
    assert_eq!(
        Book::find(Id::new(101))
            .on(db)
            .await
            .unwrap()
            .name
            .unwrap()
            .0,
        ""
    );
    // A column default the database supplies reads back (`..columns_with_default_values`).
    raw::execute("INSERT INTO api_book (id, format) VALUES (102, 'ebook')")
        .run()
        .on(db)
        .await
        .unwrap();
    assert_eq!(
        Book::find(Id::new(102))
            .on(db)
            .await
            .unwrap()
            .name
            .unwrap()
            .0,
        "<untitled>"
    );
    // A created row with the column left to the default stores it unencrypted until `encrypt`.
    let defaulted = Book::find(Id::new(102))
        .on(db)
        .await
        .unwrap()
        .encrypt()
        .on(db)
        .await
        .unwrap();
    assert_eq!(defaulted.name.as_ref().unwrap().0, "<untitled>");
    let stored = RawBook::find(Id::new(102))
        .on(db)
        .await
        .unwrap()
        .name
        .unwrap();
    assert!(Encrypted::<Det>::encrypted(&stored));
}

#[tokio::test]
async fn nil_empty_and_default_values() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE api_book (id INTEGER PRIMARY KEY, name TEXT DEFAULT '<untitled>', format TEXT)",
    )
    .run().on(&db)
    .await
    .unwrap();
    nil_empty_default(&db).await;
}

#[tokio::test]
async fn nil_empty_and_default_values_postgres() {
    let Ok(url) = crate::common::pg_test_url() else {
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS api_book")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute(
        "CREATE TABLE api_book (id BIGSERIAL PRIMARY KEY, name TEXT DEFAULT '<untitled>', format TEXT)",
    )
    .run().on(&db)
    .await
    .unwrap();
    nil_empty_default(&db).await;
    raw::execute("DROP TABLE api_book")
        .run()
        .on(&db)
        .await
        .unwrap();
}

// ---- `test_track_previous_changes_properly_for_encrypted_attributes` ---------------------------

#[model(table_name = "api_titled")]
pub struct Titled {
    pub id: Id<Titled>,
    pub name: Option<Encrypted<Rand>>,
    pub format: Option<String>,
}

async fn previous_changes(db: &Db) {
    let book = Titled::new()
        .set(Titled::name, Some(Encrypted::new("Dune")))
        .create()
        .on(db)
        .await
        .unwrap();
    // A write to another column leaves the encrypted one unchanged.
    let other = book
        .clone()
        .change()
        .set(Titled::format, Some("pb".to_owned()))
        .update_saved()
        .on(db)
        .await
        .unwrap();
    assert!(!other.saved_change_to_attribute(Titled::name));
    // Writing the same plaintext again is no change, although a fresh seal differs (random IV).
    let same = other
        .into_record()
        .change()
        .set(Titled::name, Some(Encrypted::new("Dune")))
        .update_saved()
        .on(db)
        .await
        .unwrap();
    assert!(!same.has_saved_changes());
    let changing = same
        .into_record()
        .change()
        .set(Titled::name, Some(Encrypted::new("Dune")));
    assert!(!changing.has_changes_to_save());
    // A different plaintext is, with the plaintext on both sides.
    let renamed = changing
        .set(Titled::name, Some(Encrypted::new("A new title!")))
        .update_saved()
        .on(db)
        .await
        .unwrap();
    assert!(renamed.saved_change_to_attribute(Titled::name));
    let (was, now) = renamed.saved_change_to(Titled::name).unwrap();
    assert_eq!(was.unwrap().0, "Dune");
    assert_eq!(now.unwrap().0, "A new title!");
}

#[tokio::test]
async fn previous_changes_of_encrypted_attributes() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE api_titled (id INTEGER PRIMARY KEY, name TEXT, format TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    previous_changes(&db).await;
}

#[tokio::test]
async fn previous_changes_of_encrypted_attributes_postgres() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS api_titled")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE api_titled (id BIGSERIAL PRIMARY KEY, name TEXT, format TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    previous_changes(&db).await;
    raw::execute("DROP TABLE api_titled")
        .run()
        .on(&db)
        .await
        .unwrap();
}

// ---- app-side default (`test_support_encrypted_attributes_defined_on_columns_with_default_values`)

fn untitled() -> Encrypted<Det> {
    Encrypted::new("<untitled>")
}

#[model(table_name = "api_defaulted")]
pub struct Defaulted {
    pub id: Id<Defaulted>,
    #[column(generate = untitled)]
    pub name: Option<Encrypted<Det>>,
}

#[model(table_name = "api_defaulted")]
pub struct RawDefaulted {
    pub id: Id<RawDefaulted>,
    pub name: Option<String>,
}

async fn app_side_default(db: &Db) {
    // `EncryptedBook.create!` stores the default encrypted, not as plain text.
    let book = Defaulted::new().create().on(db).await.unwrap();
    assert_eq!(book.name.as_ref().unwrap().0, "<untitled>");
    let stored = RawDefaulted::find(Id::new(*book.id.get()))
        .on(db)
        .await
        .unwrap()
        .name
        .unwrap();
    assert!(Encrypted::<Det>::encrypted(&stored));
    // A value given wins over the default.
    let given = Defaulted::new()
        .set(Defaulted::name, Some(Encrypted::new("Dune")))
        .create()
        .on(db)
        .await
        .unwrap();
    assert_eq!(given.name.unwrap().0, "Dune");
}

#[tokio::test]
async fn encrypted_default_is_stored_encrypted() {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE api_defaulted (id INTEGER PRIMARY KEY, name TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    app_side_default(&db).await;
}

#[tokio::test]
async fn encrypted_default_is_stored_encrypted_postgres() {
    let Ok(url) = crate::common::pg_test_url() else {
        eprintln!("ORM_PG_URL is not set; the Postgres run is skipped");
        return;
    };
    let db = Db::connect(&url).await.unwrap();
    raw::execute("DROP TABLE IF EXISTS api_defaulted")
        .run()
        .on(&db)
        .await
        .unwrap();
    raw::execute("CREATE TABLE api_defaulted (id BIGSERIAL PRIMARY KEY, name TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    app_side_default(&db).await;
    raw::execute("DROP TABLE api_defaulted")
        .run()
        .on(&db)
        .await
        .unwrap();
}
