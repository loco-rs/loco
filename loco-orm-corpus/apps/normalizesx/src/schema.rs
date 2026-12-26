//! Normalizesx (D2001): `normalizes` in its variants. `email`: strip and downcase. `phone`: digits only,
//! blank becomes nil. `nickname`: `apply_to_nil` (a missing nickname becomes "anon"). `code`: upcase.
//! `ssn`: encrypted (deterministic) and normalized (dashes removed).

use std::sync::OnceLock;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};

pub struct CreateNormalizesx;

impl Change for CreateNormalizesx {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("email").limit(40);
            t.string("phone").limit(20).null();
            t.string("nickname").limit(20).null();
            t.string("code").limit(10);
            t.text("ssn").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_normalizesx", CreateNormalizesx),
    )
    .up()
    .await
    .expect("migrate");
}

/// The keys both sides configure.
pub struct Ssn;
impl Scheme for Ssn {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        static KEYS: OnceLock<Encryptor> = OnceLock::new();
        KEYS.get_or_init(|| {
            let config: EncryptionConfig = serde_json::from_value(serde_json::json!({
                "primary_key": "primary-secret",
                "deterministic_key": "deterministic-secret",
                "key_derivation_salt": "normalizesx-salt",
                "support_unencrypted_data": false,
            }))
            .expect("config");
            Encryptor::new(&config).expect("encryptor")
        })
    }
}

/// `normalizes :email, with: ->(e) { e.strip.downcase }`.
fn email(value: String) -> String {
    value.trim().to_lowercase()
}

/// `normalizes :phone, with: ->(p) { p.delete("^0-9").presence }`.
fn phone(value: String) -> Option<String> {
    let digits: String = value.chars().filter(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

/// `normalizes :nickname, with: ->(n) { n.nil? ? "anon" : n.strip }, apply_to_nil: true`.
fn nickname(value: Option<String>) -> Option<String> {
    Some(value.map_or_else(|| "anon".to_owned(), |n| n.trim().to_owned()))
}

/// `normalizes :code, with: ->(c) { c.upcase }`.
fn code(value: String) -> String {
    value.to_uppercase()
}

/// `normalizes :ssn, with: ->(s) { s.delete("-") }` over an encrypted column.
fn ssn(value: Encrypted<Ssn>) -> Option<Encrypted<Ssn>> {
    Some(Encrypted::new(value.0.replace('-', "")))
}

#[model]
pub struct User {
    pub id: Id<User>,
    #[column(normalize = email)]
    pub email: String,
    #[column(normalize = phone)]
    pub phone: Option<String>,
    #[column(normalize = nickname, apply_to_nil)]
    pub nickname: Option<String>,
    #[column(normalize = code)]
    pub code: String,
    #[column(normalize = ssn)]
    pub ssn: Option<Encrypted<Ssn>>,
}
