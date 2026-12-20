//! Encrypted attribute options (D911): downcase, previous schemes, `ciphertext_for`,
//! encrypted?, and extended deterministic queries.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Previous, Scheme};
use std::sync::OnceLock;

fn enc(primary: &str, det: &str, plain_ok: bool) -> Encryptor {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": primary, "deterministic_key": det,
        "key_derivation_salt": "salt", "support_unencrypted_data": plain_ok,
    }))
    .unwrap();
    Encryptor::new(&cfg).unwrap()
}

static OLD: OnceLock<Encryptor> = OnceLock::new();
fn old() -> &'static Encryptor {
    OLD.get_or_init(|| enc("old-primary", "old-det", false))
}
static NEW: OnceLock<Encryptor> = OnceLock::new();
fn new_keys() -> &'static Encryptor {
    NEW.get_or_init(|| enc("new-primary", "new-det", true))
}

pub struct Legacy;
impl Scheme for Legacy {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        old()
    }
}

pub struct Current;
impl Scheme for Current {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    fn previous() -> &'static [Previous] {
        &[Previous {
            encryptor: old,
            deterministic: true,
            downcase: false,
        }]
    }
    fn encryptor() -> &'static Encryptor {
        new_keys()
    }
}

#[model(table_name = "attr_people")]
pub struct Person {
    pub id: Id<Person>,
    pub email: Option<Encrypted<Current>>,
}

#[model(table_name = "attr_people")]
pub struct OnDisk {
    pub id: Id<OnDisk>,
    pub email: Option<String>,
}

async fn setup() -> Db {
    let db = Db::connect("sqlite::memory:").await.unwrap();
    raw::execute("CREATE TABLE attr_people (id INTEGER PRIMARY KEY, email TEXT)")
        .run()
        .on(&db)
        .await
        .unwrap();
    db
}

#[test]
fn ciphertext_for_downcases_and_is_encrypted_detects_messages() {
    let a = Encrypted::<Current>::ciphertext_for("Ann@Example.COM").unwrap();
    let b = Encrypted::<Current>::ciphertext_for("ann@example.com").unwrap();
    assert_eq!(a, b);
    assert!(Encrypted::<Current>::encrypted(&a));
    assert!(!Encrypted::<Current>::encrypted("ann@example.com"));
    assert_eq!(
        Encrypted::<Current>::decrypt_text(&a).unwrap(),
        "ann@example.com"
    );
}

#[test]
fn previous_scheme_data_is_read_and_found() {
    let legacy = Encrypted::<Legacy>::ciphertext_for("Bob@x.io").unwrap();
    // Decrypts through the previous scheme (original case, it was stored without downcase).
    assert_eq!(
        Encrypted::<Current>::decrypt_text(&legacy).unwrap(),
        "Bob@x.io"
    );
    // Candidates: current ciphertext, the previous one, and the plain text.
    let c = Encrypted::<Current>::candidates("Bob@x.io");
    assert_eq!(c.len(), 3);
}

#[tokio::test]
async fn extended_query_finds_current_previous_and_plain_rows() {
    let db = setup().await;
    let legacy = Encrypted::<Legacy>::ciphertext_for("bob@x.io").unwrap();
    let now = Encrypted::<Current>::ciphertext_for("bob@x.io").unwrap();
    for (i, v) in [
        (1, legacy),
        (2, now),
        (3, "bob@x.io".to_owned()),
        (4, "other".to_owned()),
    ] {
        raw::execute("INSERT INTO attr_people (id, email) VALUES (?, ?)")
            .bind(i)
            .bind(v)
            .run()
            .on(&db)
            .await
            .unwrap();
    }
    let found = Person::filter(Person::email.in_list(Encrypted::<Current>::candidates("bob@x.io")))
        .all()
        .on(&db)
        .await
        .unwrap();
    let mut ids: Vec<i64> = found.iter().map(|p| *p.id.get()).collect();
    ids.sort_unstable();
    assert_eq!(ids, vec![1, 2, 3]);
    assert!(found
        .iter()
        .all(|p| p.email.as_ref().unwrap().0 == "bob@x.io"));
    // A plain equality query only sees the current scheme.
    let only = Person::filter(Person::email.eq(Encrypted::<Current>::new("BOB@x.io")))
        .all()
        .on(&db)
        .await
        .unwrap();
    assert_eq!(only.len(), 1);
    // Creating downcases what is stored.
    let p = Person::new()
        .set(Person::email, Some(Encrypted::new("Carl@X.io")))
        .create()
        .on(&db)
        .await
        .unwrap();
    let disk = OnDisk::find(Id::new(*p.id.get())).on(&db).await.unwrap();
    assert_eq!(
        Encrypted::<Current>::decrypt_text(disk.email.as_deref().unwrap()).unwrap(),
        "carl@x.io"
    );
}
