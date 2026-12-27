//! `ignore_case` encrypted attributes: a folded queryable column plus an `original_*`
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

#[model(table_name = "d972_people")]
pub struct Person {
    pub id: Id<Person>,
    pub name: Option<Encrypted<Folded>>,
    pub original_name: Option<Encrypted<Original>>,
}

#[model(table_name = "d972_people")]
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
    .run()
    .on(&db)
    .await
    .unwrap();
    db
}

async fn insert(db: &Db, plain: &str) {
    let (name, original_name) = Name::pair(plain);
    Person::new()
        .set(Person::name, Some(name))
        .set(Person::original_name, Some(original_name))
        .create()
        .on(db)
        .await
        .unwrap();
}

#[tokio::test]
async fn queries_ignore_case_and_reading_keeps_it() {
    let db = setup().await;
    insert(&db, "Alice Smith").await;
    for q in ["alice smith", "ALICE SMITH", "Alice Smith"] {
        let found = Person::filter(Person::name.eq(Name::query(q)))
            .all()
            .on(&db)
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
        .all()
        .on(&db)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn both_columns_are_encrypted_on_disk() {
    let db = setup().await;
    insert(&db, "Alice").await;
    let row = OnDisk::all().on(&db).await.unwrap().remove(0);
    let (n, o) = (row.name.unwrap(), row.original_name.unwrap());
    assert!(!n.contains("lice") && !o.contains("lice"));
    assert!(Encrypted::<Folded>::encrypted(&n));
    assert!(Encrypted::<Original>::encrypted(&o));
    assert_eq!(Encrypted::<Folded>::decrypt_text(&n).unwrap(), "alice");
    assert_eq!(Encrypted::<Original>::decrypt_text(&o).unwrap(), "Alice");
}

#[tokio::test]
async fn update_rewrites_both_columns() {
    let db = setup().await;
    insert(&db, "Alice").await;
    let p = Person::all().on(&db).await.unwrap().remove(0);
    let (name, original_name) = Name::pair("BOB Jones");
    p.change()
        .set(Person::name, Some(name))
        .set(Person::original_name, Some(original_name))
        .update()
        .on(&db)
        .await
        .unwrap();
    let p = Person::filter(Person::name.eq(Name::query("bob jones")))
        .first()
        .on(&db)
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
    // so unencrypted legacy data is found only in its folded form.
    raw::execute("INSERT INTO d972_people (id, name) VALUES (1, 'plain value')")
        .run()
        .on(&db)
        .await
        .unwrap();
    let p = Person::all().on(&db).await.unwrap().remove(0);
    assert!(p.original_name.is_none());
    assert_eq!(
        Name::read(p.name.as_ref(), p.original_name.as_ref()).as_deref(),
        Some("plain value")
    );
    // queries also reach unencrypted data when the encryptor supports it
    let hits = Person::filter(Person::name.in_list(Name::queries("Plain VALUE")))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
}

/// Rails' reader answers `name` itself when the column is not encrypted and unencrypted data is supported.
#[tokio::test]
async fn a_row_in_clear_text_reads_its_own_column() {
    let db = setup().await;
    insert(&db, "Alice").await;
    let shown = async || {
        let person = Person::all().on(&db).await.unwrap().remove(0);
        Name::read(person.name.as_ref(), person.original_name.as_ref())
    };
    assert_eq!(shown().await.as_deref(), Some("Alice"));
    for (sql, name) in [
        ("UPDATE d972_people SET name = 'Dune'", Some("Dune")),
        ("UPDATE d972_people SET name = NULL", None),
    ] {
        raw::execute(sql).run().on(&db).await.unwrap();
        assert_eq!(shown().await.as_deref(), name, "{sql}");
    }
}

/// `ciphertext_for` is what the row holds until the value changes; a write always encrypts the value it has.
#[tokio::test]
async fn the_ciphertext_of_an_unchanged_value_is_the_stored_one() {
    let db = setup().await;
    insert(&db, "Alice").await;
    let stored = async || OnDisk::all().on(&db).await.unwrap().remove(0);
    let mut person = Person::all().on(&db).await.unwrap().remove(0);
    let of = |person: &Person| person.ciphertext_for("original_name");
    let first = stored().await.original_name;
    assert_eq!(of(&person), first);
    assert_eq!(of(&person.clone()), first);
    assert_eq!(person.ciphertext_for("name"), stored().await.name);

    // The value is changed in place: its ciphertext is a new one, and that is what a write stores.
    person.original_name.as_mut().unwrap().0 = "Bob".to_owned();
    let changed = of(&person).unwrap();
    assert_ne!(Some(&changed), first.as_ref());
    assert_eq!(
        Encrypted::<Original>::decrypt_text(&changed).unwrap(),
        "Bob"
    );
    let read = Person::all().on(&db).await.unwrap().remove(0);
    let changes = read.change();
    let set = changes.set(Person::original_name, person.original_name.clone());
    let saved = set.update().on(&db).await.unwrap();
    let now = stored().await.original_name;
    assert_eq!(
        Encrypted::<Original>::decrypt_text(now.as_ref().unwrap()).unwrap(),
        "Bob"
    );
    assert_eq!(of(&saved), now);

    // Clear text is not the ciphertext of anything.
    raw::execute("UPDATE d972_people SET original_name = 'Eve'")
        .run()
        .on(&db)
        .await
        .unwrap();
    let person = Person::all().on(&db).await.unwrap().remove(0);
    assert!(Encrypted::<Original>::encrypted(&of(&person).unwrap()));
}
