//! Secrets (XF, D1837): migrations, encryption schemes and models.

use indexmap::IndexMap;
use std::sync::OnceLock;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{AsText, Encrypted, EncryptionConfig, Encryptor, Previous, Scheme, Serialized};

pub struct CreateSecrets;

impl Change for CreateSecrets {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("name").limit(32);
            t.text("token");
            t.text("tier");
            t.text("email").null();
            t.text("original_email").null();
            t.text("pin").null();
            t.text("recovery").null();
            t.text("prefs").null();
            t.text("profile").null();
            t.unique("name");
            t.unique("token");
            t.unique("email");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000004, "create_secrets", CreateSecrets),
    )
    .up()
    .await
    .expect("migrate");
}

fn build(key: &str, det: &str) -> Encryptor {
    let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
        "primary_key": key, "deterministic_key": det,
        "key_derivation_salt": "secrets-salt", "support_unencrypted_data": true,
    }))
    .expect("config");
    Encryptor::new(&cfg).expect("encryptor")
}

static CURRENT: OnceLock<Encryptor> = OnceLock::new();
static OLD: OnceLock<Encryptor> = OnceLock::new();
pub fn current() -> &'static Encryptor {
    CURRENT.get_or_init(|| build("secrets-primary", "secrets-det"))
}
pub fn old() -> &'static Encryptor {
    OLD.get_or_init(|| build("secrets-old", "secrets-old"))
}

/// `encrypts :token, deterministic: true`.
pub struct Token;
impl Scheme for Token {
    const DETERMINISTIC: bool = true;
    const FIXED: bool = true;
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// `encrypts :tier, deterministic: true`.
pub struct Tier;
impl Scheme for Tier {
    const DETERMINISTIC: bool = true;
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
/// `encrypts :pin`.
pub struct Pin;
impl Scheme for Pin {
    fn encryptor() -> &'static Encryptor {
        current()
    }
}
/// `encrypts :recovery, previous: { key: "secrets-old" }`.
pub struct Recovery;
impl Scheme for Recovery {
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
pub struct OldRecovery;
impl Scheme for OldRecovery {
    fn encryptor() -> &'static Encryptor {
        old()
    }
}

pub type Email = loco_orm::IgnoreCase<EmailFolded, EmailOriginal>;

#[model(filter_attributes = [loco_orm::AttrFilter::name_contains("token"), loco_orm::AttrFilter::name_contains("pin")])]
pub struct Account {
    pub id: Id<Account>,
    pub name: String,
    pub token: Encrypted<Token>,
    pub tier: Encrypted<Tier>,
    pub email: Option<Encrypted<EmailFolded>>,
    pub original_email: Option<Encrypted<EmailOriginal>>,
    pub pin: Option<Encrypted<Pin>>,
    pub recovery: Option<Encrypted<Recovery>>,
    pub prefs: Option<AsText<Serialized<IndexMap<String, String>>>>,
    pub profile: Option<AsText<Serialized<IndexMap<String, String>>>>,
}

/// `accounts` as the pre-rotation code wrote it.
#[model(table_name = "accounts")]
pub struct OldAccount {
    pub id: Id<OldAccount>,
    pub name: String,
    pub token: Encrypted<Token>,
    pub tier: Encrypted<Tier>,
    pub recovery: Option<Encrypted<OldRecovery>>,
}

/// `accounts` as the database holds it.
#[model(table_name = "accounts")]
pub struct Stored {
    pub id: Id<Stored>,
    pub name: String,
    pub token: String,
    pub tier: String,
    pub email: Option<String>,
    pub pin: Option<String>,
    pub prefs: Option<String>,
    pub profile: Option<String>,
}
