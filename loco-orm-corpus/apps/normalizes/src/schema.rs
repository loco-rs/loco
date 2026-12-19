//! Migrations and models for the normalizes app, written from the guide.

use std::sync::OnceLock;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};

pub struct CreateUsers;
impl Change for CreateUsers {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("email").limit(128);
            t.string("name").limit(64);
            t.string("nickname").limit(32).null();
            t.string("phone").limit(32).null();
            t.string("first_name").limit(32);
            t.string("last_name").limit(32);
            t.string("country").limit(8).null();
            t.string("tax_id").limit(255).null();
            t.timestamps();
            t.unique("email");
        });
    }
}

pub async fn migrate(db: &Db) {
    let all = Migrations::new().add(20260101000001, "create_users", CreateUsers);
    Migrator::new(db, all).up().await.expect("migrate");
}

fn keys() -> &'static Encryptor {
    static KEYS: OnceLock<Encryptor> = OnceLock::new();
    KEYS.get_or_init(|| {
        let cfg: EncryptionConfig = serde_json::from_value(serde_json::json!({
            "primary_key": "primary-secret", "deterministic_key": "det-secret", "key_derivation_salt": "salt",
            "support_unencrypted_data": true,
        }))
        .unwrap();
        Encryptor::new(&cfg).unwrap()
    })
}

/// `encrypts :tax_id, deterministic: true`
pub struct Det;
impl Scheme for Det {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        keys()
    }
}

// ---- normalizers: `normalizes :email, with: ->(e) { e.strip.downcase }` and friends
pub fn strip_down(s: String) -> String {
    s.trim().to_lowercase()
}
pub fn squish(s: String) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// `normalizes :phone, with: ->(p) { p.delete("^0-9").presence }`
pub fn digits(s: String) -> Option<String> {
    let d: String = s.chars().filter(char::is_ascii_digit).collect();
    (!d.is_empty()).then_some(d)
}
pub fn capitalize(s: String) -> String {
    let s = s.trim().to_lowercase();
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| {
        f.to_uppercase().collect::<String>() + c.as_str()
    })
}
/// `normalizes :country, with: ->(c) { c.strip.upcase.presence }`
/// `normalizes :tax_id, with: ->(t) { t.delete("-") }` over `encrypts :tax_id, deterministic: true`
pub fn undash(e: Encrypted<Det>) -> Option<Encrypted<Det>> {
    Some(Encrypted::new(e.0.replace('-', "")))
}
/// `normalizes :nickname, with: ->(n) { n.to_s.strip.presence || "anon" }, apply_to_nil: true`
pub fn anon(n: Option<String>) -> Option<String> {
    let t = n.unwrap_or_default().trim().to_owned();
    Some(if t.is_empty() { "anon".to_owned() } else { t })
}
pub fn upcase(s: String) -> Option<String> {
    let u = s.trim().to_uppercase();
    (!u.is_empty()).then_some(u)
}

#[model(timestamps)]
pub struct User {
    pub id: Id<User>,
    #[column(normalize = strip_down)]
    #[validate(uniqueness)]
    pub email: String,
    #[column(normalize = squish)]
    pub name: String,
    #[column(normalize = anon, apply_to_nil)]
    pub nickname: Option<String>,
    #[column(normalize = digits)]
    pub phone: Option<String>,
    #[column(normalize = capitalize)]
    pub first_name: String,
    #[column(normalize = capitalize)]
    pub last_name: String,
    #[column(normalize = upcase)]
    pub country: Option<String>,
    #[column(normalize = undash)]
    pub tax_id: Option<Encrypted<Det>>,
}
