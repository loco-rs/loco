//! Migrations, encryption schemes and models, written from the guide alone.

use std::sync::OnceLock;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Previous, Scheme};

pub struct CreateVault;

impl Change for CreateVault {
    fn change(&self, s: &mut Schema) {
        s.create_table("members", |t| {
            t.id();
            t.string("handle").limit(32);
            t.text("email").null();
            t.text("original_email").null();
            t.text("ssn").null();
            t.text("notes").null();
            t.string("plan").limit(16);
            t.timestamp("created_at");
            t.unique("handle");
            t.unique("email");
            t.unique("ssn");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_vault", CreateVault),
    )
    .up()
    .await
    .expect("migrate");
}

// ---- keys ------------------------------------------------------------------------------------

fn build(key: &str, det: &str) -> Encryptor {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": key, "deterministic_key": det,
        "key_derivation_salt": "vault-salt", "support_unencrypted_data": true,
    }))
    .expect("config");
    Encryptor::new(&cfg).expect("encryptor")
}

static CURRENT: OnceLock<Encryptor> = OnceLock::new();
static OLD: OnceLock<Encryptor> = OnceLock::new();
/// The keys in force today.
pub fn current() -> &'static Encryptor {
    CURRENT.get_or_init(|| build("vault-primary", "vault-det"))
}
/// The keys before the rotation; both the random and the deterministic key are `vault-old`.
pub fn old() -> &'static Encryptor {
    OLD.get_or_init(|| build("vault-old", "vault-old"))
}

fn old_det() -> Previous {
    Previous {
        encryptor: old,
        deterministic: true,
        downcase: false,
    }
}
fn old_det_down() -> Previous {
    Previous {
        encryptor: old,
        deterministic: true,
        downcase: true,
    }
}

/// `encrypts :ssn, deterministic: true, previous: { deterministic: true, key: "vault-old" }`.
pub struct Ssn;
impl Scheme for Ssn {
    const DETERMINISTIC: bool = true;
    const FIXED: bool = true;
    fn previous() -> &'static [Previous] {
        static P: OnceLock<[Previous; 1]> = OnceLock::new();
        P.get_or_init(|| [old_det()])
    }
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// `encrypts :email, deterministic: true, ignore_case: true`: the downcased, queryable column.
pub struct EmailFolded;
impl Scheme for EmailFolded {
    const DETERMINISTIC: bool = true;
    const FIXED: bool = true;
    const DOWNCASE: bool = true;
    fn previous() -> &'static [Previous] {
        static P: OnceLock<[Previous; 1]> = OnceLock::new();
        P.get_or_init(|| [old_det_down()])
    }
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// The `original_email` column that keeps the case.
pub struct EmailOriginal;
impl Scheme for EmailOriginal {
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// `encrypts :notes, previous: { key: "vault-old" }`.
pub struct Notes;
impl Scheme for Notes {
    fn previous() -> &'static [Previous] {
        static P: OnceLock<[Previous; 1]> = OnceLock::new();
        P.get_or_init(|| {
            [Previous {
                encryptor: old,
                deterministic: false,
                downcase: false,
            }]
        })
    }
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// The same two attributes as they were written before the rotation.
pub struct OldSsn;
impl Scheme for OldSsn {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        old()
    }
}
pub struct OldNotes;
impl Scheme for OldNotes {
    fn encryptor() -> &'static Encryptor {
        old()
    }
}

pub type Email = loco_orm::IgnoreCase<EmailFolded, EmailOriginal>;

// ---- models ----------------------------------------------------------------------------------

#[model]
pub struct Member {
    pub id: Id<Member>,
    pub handle: String,
    pub email: Option<Encrypted<EmailFolded>>,
    pub original_email: Option<Encrypted<EmailOriginal>>,
    pub ssn: Option<Encrypted<Ssn>>,
    pub notes: Option<Encrypted<Notes>>,
    pub plan: String,
    pub created_at: Timestamp,
}

/// `members` as the pre-rotation code wrote it: only `ssn` and `notes`, under the old keys.
#[model(table_name = "members")]
pub struct OldKeyMember {
    pub id: Id<OldKeyMember>,
    pub handle: String,
    pub ssn: Option<Encrypted<OldSsn>>,
    pub notes: Option<Encrypted<OldNotes>>,
    pub plan: String,
    pub created_at: Timestamp,
}

/// `members` as the database holds it: every encrypted column as the stored text.
#[model(table_name = "members")]
pub struct Stored {
    pub id: Id<Stored>,
    pub handle: String,
    pub email: Option<String>,
    pub original_email: Option<String>,
    pub ssn: Option<String>,
    pub notes: Option<String>,
}
