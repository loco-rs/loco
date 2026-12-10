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
    BODY_PROVIDER.get_or_init(|| {
        DerivedSecretKeyProvider::new(&["my post body secret!"], super::common::SALT)
    })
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

/// `encrypts :name, deterministic: true, downcase: true` (the queryable half of `ignore_case: true`).
pub struct DetDown;
impl Scheme for DetDown {
    const DETERMINISTIC: bool = true;
    const DOWNCASE: bool = true;
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}

/// `encrypts :name, previous: { deterministic: true }` (`EncryptedAuthor`).
pub struct Auth;
impl Scheme for Auth {
    fn previous() -> &'static [loco_orm::encryption::Previous] {
        &[loco_orm::encryption::Previous {
            encryptor: lenient,
            deterministic: true,
            downcase: false,
        }]
    }
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}

/// `Post` itself: no encrypted attribute.
#[model(table = "posts")]
pub struct PlainPost {
    pub id: Id<PlainPost>,
    pub title: String,
    pub body: String,
}

#[model(table = "authors")]
pub struct EncAuthor {
    pub id: Id<EncAuthor>,
    pub name: Encrypted<Auth>,
}

#[model(table = "authors")]
pub struct AuthorDisk {
    pub id: Id<AuthorDisk>,
    pub name: String,
}

/// `EncryptedBookThatIgnoresCase`: a deterministic downcased `name` and the `original_name` that keeps the case.
#[model(table = "encrypted_books")]
pub struct IcBook {
    pub id: Id<IcBook, i32>,
    pub name: Option<Encrypted<DetDown>>,
    pub original_name: Option<Encrypted<Plain>>,
}

pub type IcName = loco_orm::IgnoreCase<DetDown, Plain>;

static STRICT: OnceLock<Encryptor> = OnceLock::new();
/// `support_unencrypted_data = false`.
pub fn strict() -> &'static Encryptor {
    STRICT.get_or_init(|| Encryptor::new(&config(false)).unwrap())
}

/// `encrypts :name, deterministic: true, support_unencrypted_data: false` while the configuration allows it.
pub struct OptOut;
impl Scheme for OptOut {
    const DETERMINISTIC: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(false);
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}

/// `encrypts :name, deterministic: true, support_unencrypted_data: true` (the configuration may refuse it).
pub struct OptIn;
impl Scheme for OptIn {
    const DETERMINISTIC: bool = true;
    const SUPPORT_UNENCRYPTED: Option<bool> = Some(true);
    fn encryptor() -> &'static Encryptor {
        strict()
    }
}

#[model(table = "encrypted_books")]
pub struct DowncaseBook {
    pub id: Id<DowncaseBook, i32>,
    pub name: Option<Encrypted<DetDown>>,
}

#[model(table = "encrypted_books")]
pub struct OptOutBook {
    pub id: Id<OptOutBook, i32>,
    pub name: Option<Encrypted<OptOut>>,
}

#[model(table = "encrypted_books")]
pub struct OptInBook {
    pub id: Id<OptInBook, i32>,
    pub name: Option<Encrypted<OptIn>>,
}

/// `support_unencrypted_data = false` on a post title.
pub struct StrictPlain;
impl Scheme for StrictPlain {
    fn encryptor() -> &'static Encryptor {
        strict()
    }
}

#[model(table = "posts")]
pub struct StrictPost {
    pub id: Id<StrictPost>,
    pub title: Encrypted<StrictPlain>,
}

/// `encrypts :name, deterministic: true, downcase: false` with `previous: [{ downcase: true, deterministic: true }]`.
pub struct Old;
impl Scheme for Old {
    const DETERMINISTIC: bool = true;
    fn previous() -> &'static [loco_orm::encryption::Previous] {
        &[loco_orm::encryption::Previous { encryptor: lenient, deterministic: true, downcase: true }]
    }
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}

/// `EncryptedBookWithUniquenessValidation`.
#[model(table = "encrypted_books")]
pub struct UqBook {
    pub id: Id<UqBook, i32>,
    #[validate(unique)]
    pub name: Option<Encrypted<Det>>,
}

/// `EncryptedBookWithDowncaseName`.
#[model(table = "encrypted_books")]
pub struct UqDowncase {
    pub id: Id<UqDowncase, i32>,
    #[validate(unique)]
    pub name: Option<Encrypted<DetDown>>,
}

#[model(table = "encrypted_books")]
pub struct UqOptOut {
    pub id: Id<UqOptOut, i32>,
    #[validate(unique)]
    pub name: Option<Encrypted<OptOut>>,
}

#[model(table = "encrypted_books")]
pub struct UqOptIn {
    pub id: Id<UqOptIn, i32>,
    #[validate(unique)]
    pub name: Option<Encrypted<OptIn>>,
}

#[model(table = "encrypted_books")]
pub struct UqOld {
    pub id: Id<UqOld, i32>,
    #[validate(unique)]
    pub name: Option<Encrypted<Old>>,
}

/// `encrypts :logo, message_serializer: MessagePackMessageSerializer.new`.
pub struct Blob;
impl loco_orm::msgpack::BinaryScheme for Blob {
    fn encryptor() -> &'static Encryptor {
        lenient()
    }
}

#[model(table = "encrypted_books")]
pub struct LogoBook {
    pub id: Id<LogoBook, i32>,
    pub logo: Option<loco_orm::msgpack::EncryptedBinary<Blob>>,
}

#[model(table = "encrypted_books")]
pub struct LogoDisk {
    pub id: Id<LogoDisk, i32>,
    pub logo: Option<Vec<u8>>,
}
