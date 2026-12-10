//! `ignore_case` encrypted attributes (D972): a folded queryable column plus an `original_*`
//! column that keeps the case.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, IgnoreCase, Scheme};
use std::sync::OnceLock;

static KEYS: OnceLock<Encryptor> = OnceLock::new();
fn keys() -> &'static Encryptor {
    KEYS.get_or_init(|| {
        let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "p", "deterministic_key": "d",
            "key_derivation_salt": "salt", "support_unencrypted_data": true,
        }))
        .unwrap();
        Encryptor::new(&cfg).unwrap()
    })
}

pub struct Folded;
impl Scheme for Folded {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
pub struct Original;
impl Scheme for Original {
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}
type Name = IgnoreCase<Folded, Original>;

#[model(table = "d972_people")]
pub struct Person {
    pub id: Id<Person>,
    pub name: Option<Encrypted<Folded>>,
    pub original_name: Option<Encrypted<Original>>,
}

#[model(table = "d972_people")]
pub struct OnDisk {
    pub id: Id<OnDisk>,
    pub name: Option<String>,
    pub original_name: Option<String>,
}

async fn setup() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute(
        "CREATE TABLE d972_people (id INTEGER PRIMARY KEY, name TEXT, original_name TEXT)",
    )
    .run(&db)
    .await
    .unwrap();
    db
}

async fn insert(db: &Db, plain: &str) {
    let (name, original_name) = Name::pair(plain);
    Person::new()
        .name(Some(name))
        .original_name(Some(original_name))
        .create(db)
        .await
        .unwrap();
}

#[tokio::test]
async fn queries_ignore_case_and_reading_keeps_it() {
    let db = setup().await;
    insert(&db, "Alice Smith").await;
    for q in ["alice smith", "ALICE SMITH", "Alice Smith"] {
        let found = Person::filter(Person::name.eq(Name::query(q)))
            .all(&db)
            .await
            .unwrap();
        assert_eq!(found.len(), 1, "{q}");
        let p = &found[0];
        assert_eq!(
            Name::read(p.name.as_ref(), p.original_name.as_ref()).as_deref(),
            Some("Alice Smith")
        );
    }
    assert!(Person::filter(Person::name.eq(Name::query("bob")))
        .all(&db)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn both_columns_are_encrypted_on_disk() {
    let db = setup().await;
    insert(&db, "Alice").await;
    let row = OnDisk::all(&db).await.unwrap().remove(0);
    let (n, o) = (row.name.unwrap(), row.original_name.unwrap());
    assert!(!n.contains("lice") && !o.contains("lice"));
    assert!(Encrypted::<Folded>::is_encrypted(&n));
    assert!(Encrypted::<Original>::is_encrypted(&o));
    assert_eq!(Encrypted::<Folded>::decrypt_text(&n).unwrap(), "alice");
    assert_eq!(Encrypted::<Original>::decrypt_text(&o).unwrap(), "Alice");
}

#[tokio::test]
async fn update_rewrites_both_columns() {
    let db = setup().await;
    insert(&db, "Alice").await;
    let p = Person::all(&db).await.unwrap().remove(0);
    let (name, original_name) = Name::pair("BOB Jones");
    p.change()
        .name(Some(name))
        .original_name(Some(original_name))
        .update(&db)
        .await
        .unwrap();
    let p = Person::filter(Person::name.eq(Name::query("bob jones")))
        .first(&db)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        Name::read(p.name.as_ref(), p.original_name.as_ref()).as_deref(),
        Some("BOB Jones")
    );
}

#[tokio::test]
async fn row_without_original_returns_the_stored_value() {
    let db = setup().await;
    // The folded column holds downcased text, and Rails' clean-text candidate downcases too
    // (D985), so unencrypted legacy data is found only in its folded form.
    raw::execute("INSERT INTO d972_people (id, name) VALUES (1, 'plain value')")
        .run(&db)
        .await
        .unwrap();
    let p = Person::all(&db).await.unwrap().remove(0);
    assert!(p.original_name.is_none());
    assert_eq!(
        Name::read(p.name.as_ref(), p.original_name.as_ref()).as_deref(),
        Some("plain value")
    );
    // Queries also reach unencrypted data when the encryptor supports it. Rails' clean-text
    // type downcases the operand like the scheme does (`Scheme#clean_text_scheme`, `downcase:
    // downcase?`), so clear text written in the folded form is found and a mixed-case clear
    // text row is not.
    let hits = Person::filter(Person::name.in_list(Name::queries("plain Value")))
        .all(&db)
        .await
        .unwrap();
    assert_eq!(hits.len(), 0);
    raw::execute("INSERT INTO d972_people (id, name) VALUES (2, 'plain value')")
        .run(&db)
        .await
        .unwrap();
    let hits = Person::filter(Person::name.in_list(Name::queries("plain Value")))
        .all(&db)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
}
