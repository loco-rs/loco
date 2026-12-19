//! Uniqueness on a deterministic encrypted attribute with previous schemes, as Rails runs it (XF, D1863; corpus app
//! `encrypt`): `extended_deterministic_uniqueness_validator.rb` queries once for the value and once per previous type
//! and files one `taken` per query that finds a row. A previous deterministic scheme that serializes to the current
//! ciphertext therefore reports the same row twice, a clear-text row once, and on a downcased attribute the previous
//! query (run under `without_encryption`, ciphertext text lowercased) finds nothing. SQLite always; Postgres when
//! `ORM_PG_URL` is set.

// Tests fail by panicking.
#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::sync::OnceLock;

use loco_orm::prelude::*;
use loco_orm::raw;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Previous, Scheme};

fn keys() -> &'static Encryptor {
    static KEYS: OnceLock<Encryptor> = OnceLock::new();
    KEYS.get_or_init(|| {
        let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "xf-primary", "deterministic_key": "xf-det", "key_derivation_salt": "xf-salt",
            "support_unencrypted_data": true
        }))
        .unwrap();
        Encryptor::new(&cfg).unwrap()
    })
}

fn previous(downcase: bool) -> &'static [Previous] {
    static P: OnceLock<[Previous; 2]> = OnceLock::new();
    &P.get_or_init(|| {
        [
            Previous {
                encryptor: keys,
                deterministic: true,
                downcase: false,
            },
            Previous {
                encryptor: keys,
                deterministic: true,
                downcase: true,
            },
        ]
    })[usize::from(downcase)..=usize::from(downcase)]
}

pub struct Plain;
impl Scheme for Plain {
    const DETERMINISTIC: bool = true;
    fn previous() -> &'static [Previous] {
        previous(false)
    }
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

pub struct Folded;
impl Scheme for Folded {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    fn previous() -> &'static [Previous] {
        previous(true)
    }
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

#[model(table_name = "xfe_people")]
pub struct Person {
    pub id: Id<Person>,
    #[validate(uniqueness)]
    pub ssn: Encrypted<Plain>,
    #[validate(uniqueness)]
    pub email: Encrypted<Folded>,
}

const SQLITE_DDL: [&str; 1] =
    ["CREATE TABLE xfe_people (id INTEGER PRIMARY KEY AUTOINCREMENT, ssn TEXT NOT NULL, email TEXT NOT NULL)"];
const POSTGRES_DDL: [&str; 2] = [
    "DROP TABLE IF EXISTS xfe_people",
    "CREATE TABLE xfe_people (id bigserial PRIMARY KEY, ssn text NOT NULL, email text NOT NULL)",
];

fn takens(r: Result<Person>, column: &str) -> usize {
    match r {
        Err(Error::Validation(e)) => e
            .details()
            .filter(|(c, k, _)| *c == column && k.code() == "taken")
            .count(),
        Err(other) => panic!("{other}"),
        Ok(_) => 0,
    }
}

async fn every_check(db: &Db, ddl: &[&str]) -> Result<()> {
    for statement in ddl {
        raw::execute(statement).run().on(db).await?;
    }
    Person::new()
        .set(Person::ssn, Encrypted::new("111"))
        .set(Person::email, Encrypted::new("A@x.com"))
        .create()
        .on(db)
        .await?;
    // The same ciphertext under the current and the previous scheme: reported twice, as Rails does.
    let dup = Person::new()
        .set(Person::ssn, Encrypted::new("111"))
        .set(Person::email, Encrypted::new("b@x.com"))
        .create()
        .on(db)
        .await;
    assert_eq!(takens(dup, "ssn"), 2);
    // A clear-text row is found by the clean-text query only.
    raw::execute("INSERT INTO xfe_people (ssn, email) VALUES ('222', 'c@x.com')")
        .run()
        .on(db)
        .await?;
    let clear = Person::new()
        .set(Person::ssn, Encrypted::new("222"))
        .set(Person::email, Encrypted::new("d@x.com"))
        .create()
        .on(db)
        .await;
    assert_eq!(takens(clear, "ssn"), 1);
    // A downcased attribute: the previous query lowercases the ciphertext text and finds nothing: one `taken`.
    let folded = Person::new()
        .set(Person::ssn, Encrypted::new("333"))
        .set(Person::email, Encrypted::new("a@X.COM"))
        .create()
        .on(db)
        .await;
    assert_eq!(takens(folded, "email"), 1);
    // No match, no error.
    assert_eq!(
        takens(
            Person::new()
                .set(Person::ssn, Encrypted::new("444"))
                .set(Person::email, Encrypted::new("e@x.com"))
                .create()
                .on(db)
                .await,
            "ssn"
        ),
        0
    );
    Ok(())
}

#[tokio::test]
async fn sqlite() -> Result<()> {
    let db = Db::connect("sqlite::memory:").await?;
    every_check(&db, &SQLITE_DDL).await
}

#[tokio::test]
async fn postgres() -> Result<()> {
    let Ok(url) = crate::common::pg_url() else {
        return Ok(());
    };
    let db = Db::connect(&url).await?;
    every_check(&db, &POSTGRES_DDL).await
}
