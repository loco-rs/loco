//! Models and schemes of the database ports (`models/post_encrypted.rb`, `book_encrypted.rb`,
//! `author_encrypted.rb`), over the conformance schema's `posts`, `encrypted_books` and `authors`.
use loco_orm::key_provider::{DerivedSecretKeyProvider, KeyProvider};
use loco_orm::prelude::*;
use loco_orm::{Encrypted, EncryptionConfig, Encryptor, Scheme};
use std::sync::OnceLock;

/// Rails' test configuration (`cases/helper.rb:112`).
pub fn config(support_unencrypted: bool) -> EncryptionConfig {
    serde_json::from_value(serde_json::json!({
        "primary_key": "test master key",
        "deterministic_key": "test deterministic key",
        "key_derivation_salt": super::common::SALT,
        "support_unencrypted_data": support_unencrypted,
    }))
    .unwrap()
}

static LENIENT: OnceLock<Encryptor> = OnceLock::new();
/// `ActiveRecord::Encryption.config.support_unencrypted_data = true` (the `setup` of most tests).
pub fn lenient() -> &'static Encryptor {
    LENIENT.get_or_init(|| Encryptor::new(&config(true)).unwrap())
}

static BODY_PROVIDER: OnceLock<DerivedSecretKeyProvider> = OnceLock::new();
fn body_provider() -> &'static DerivedSecretKeyProvider {
    BODY_PROVIDER.get_or_init(|| DerivedSecretKeyProvider::new(&["my post body secret!"], super::common::SALT))
}

pub struct Plain;
impl Scheme for Plain {
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}
/// `encrypts :body, key_provider: MutableDerivedSecretKeyProvider.new("my post body secret!")`.
pub struct BodyOwn;
impl Scheme for BodyOwn {
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
    fn key_provider() -> Option<&'static dyn KeyProvider> {
        Some(body_provider())
    }
}
/// `encrypts :name, deterministic: true`.
pub struct Det;
impl Scheme for Det {
    const DETERMINISTIC: bool = true;
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}

/// `EncryptedPost`.
#[model(table = "posts")]
pub struct EncPost {
    pub id: Id<EncPost>,
    pub title: Encrypted<Plain>,
    pub body: Encrypted<BodyOwn>,
}

/// The same rows as the text stored.
#[model(table = "posts")]
pub struct PostDisk {
    pub id: Id<PostDisk>,
    pub title: String,
    pub body: String,
}

/// `EncryptedBook`.
#[model(table = "encrypted_books")]
pub struct EncBook {
    pub id: Id<EncBook, i32>,
    pub name: Option<Encrypted<Det>>,
}

/// `UnencryptedBook`.
#[model(table = "encrypted_books")]
pub struct BookDisk {
    pub id: Id<BookDisk, i32>,
    pub name: Option<String>,
}
