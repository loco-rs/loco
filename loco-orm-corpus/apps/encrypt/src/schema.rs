//! Encrypt (XF, D1863): migrations, encryption schemes and models.

use std::sync::OnceLock;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Previous, Scheme};

pub struct CreateEncrypt;

impl Change for CreateEncrypt {
    fn change(&self, s: &mut Schema) {
        s.create_table("people", |t| {
            t.id();
            t.string("name").limit(32);
            t.text("ssn");
            t.text("email").null();
            t.text("original_email").null();
            t.text("nick").null();
            t.text("bio");
            t.text("note").null();
            t.unique("name");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000007, "create_encrypt", CreateEncrypt),
    )
    .up()
    .await
    .expect("migrate");
}

fn build(key: &str, det: &str) -> Encryptor {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": key, "deterministic_key": det,
        "key_derivation_salt": "encrypt-salt", "support_unencrypted_data": true,
    }))
    .expect("config");
    Encryptor::new(&cfg).expect("encryptor")
}

static CURRENT: OnceLock<Encryptor> = OnceLock::new();
static OLD: OnceLock<Encryptor> = OnceLock::new();
pub fn current() -> &'static Encryptor {
    CURRENT.get_or_init(|| build("encrypt-primary", "encrypt-det"))
}
pub fn old() -> &'static Encryptor {
    OLD.get_or_init(|| build("encrypt-old", "encrypt-old"))
}

/// Rails ignores `key:` for a DETERMINISTIC attribute (the deterministic key always applies): a previous
/// `{ deterministic: true, key: "encrypt-old" }` serializes to the current ciphertext, so the deterministic
/// previous schemes here use the current encryptor. Only a random scheme (`note`) rotates with `key:`.
fn prev(det: bool, down: bool) -> Previous {
    if det {
        Previous {
            encryptor: current,
            deterministic: true,
            downcase: down,
        }
    } else {
        Previous {
            encryptor: old,
            deterministic: false,
            downcase: down,
        }
    }
}

/// `encrypts :ssn, deterministic: true, previous: { deterministic: true, key: "encrypt-old" }`.
pub struct Ssn;
impl Scheme for Ssn {
    const DETERMINISTIC: bool = true;
    const FIXED: bool = true;
    fn previous() -> &'static [Previous] {
        static P: OnceLock<[Previous; 1]> = OnceLock::new();
        P.get_or_init(|| [prev(true, false)])
    }
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// `encrypts :email, deterministic: true, ignore_case: true`.
pub struct EmailFolded;
impl Scheme for EmailFolded {
    const DETERMINISTIC: bool = true;
    const FIXED: bool = true;
    const DOWNCASE: bool = true;
    fn previous() -> &'static [Previous] {
        static P: OnceLock<[Previous; 1]> = OnceLock::new();
        P.get_or_init(|| [prev(true, true)])
    }
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
pub struct EmailOriginal;
impl Scheme for EmailOriginal {
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// `encrypts :nick, deterministic: true`.
pub struct Nick;
impl Scheme for Nick {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// `encrypts :bio`.
pub struct Bio;
impl Scheme for Bio {
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// `encrypts :note, previous: { key: "encrypt-old" }`.
pub struct Note;
impl Scheme for Note {
    fn previous() -> &'static [Previous] {
        static P: OnceLock<[Previous; 1]> = OnceLock::new();
        P.get_or_init(|| [prev(false, false)])
    }
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
pub struct OldSsn;
impl Scheme for OldSsn {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
pub struct OldNote;
impl Scheme for OldNote {
    fn encryptor() -> &'static Encryptor {
        old()
    }
}

pub type Email = loco_orm::IgnoreCase<EmailFolded, EmailOriginal>;

#[model]
pub struct Person {
    pub id: Id<Person>,
    pub name: String,
    #[validate(unique)]
    pub ssn: Encrypted<Ssn>,
    #[validate(unique)]
    pub email: Option<Encrypted<EmailFolded>>,
    pub original_email: Option<Encrypted<EmailOriginal>>,
    #[validate(unique(allow_null))]
    pub nick: Option<Encrypted<Nick>>,
    pub bio: Encrypted<Bio>,
    pub note: Option<Encrypted<Note>>,
}

/// `people` as the pre-rotation code wrote it.
#[model(table = "people")]
pub struct OldPerson {
    pub id: Id<OldPerson>,
    pub name: String,
    pub ssn: Encrypted<OldSsn>,
    pub bio: Encrypted<Bio>,
    pub note: Option<Encrypted<OldNote>>,
}

/// `people` as the database holds it.
#[model(table = "people")]
pub struct Stored {
    pub id: Id<Stored>,
    pub name: String,
    pub ssn: String,
    pub email: Option<String>,
    pub nick: Option<String>,
    pub bio: String,
    pub note: Option<String>,
}
