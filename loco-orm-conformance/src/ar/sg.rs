//! Unit SG (D241): models of `signed_id_test.rb` and `token_for_test.rb`.
#![allow(missing_docs)]

use std::sync::Mutex;
use std::time::Duration;

use loco_orm::prelude::*;
use loco_orm::{purpose, token_for};
use serde_json::Value;

use crate::oracle::Dialect;
use crate::ser::Ser;

purpose!(pub V1 = "v1");
purpose!(pub V2 = "v2");

/// `Account` as the fixtures hold it, with the 63/64-character `aaaa…` column the model does not
/// map written out as Rails dumps it (a `nil`), so a whole record compares.
pub struct Padded<'a>(pub &'a crate::ar::Account);

impl Ser for Padded<'_> {
    fn ser(&self) -> Value {
        let mut value = crate::ser::record(self.0);
        // PostgreSQL cuts identifiers at 63 characters; SQLite keeps the 64 Rails spelled.
        let width = if Dialect::current() == Dialect::Postgres {
            63
        } else {
            64
        };
        value["attributes"]
            .as_object_mut()
            .map(|attributes| attributes.insert("a".repeat(width), Value::Null));
        value
    }
}

/// `Company` with the virtual `attribute :metadata, :json` Rails dumps (a `nil`).
pub struct WithMetadata<'a>(pub &'a crate::schema::c::Company);

impl Ser for WithMetadata<'_> {
    fn ser(&self) -> Value {
        let mut value = crate::ser::record(self.0);
        value["attributes"]
            .as_object_mut()
            .map(|attributes| attributes.insert("metadata".to_owned(), Value::Null));
        value
    }
}

/// `SignedIdTest::GetSignedIDInCallback`: `after_create :set_signed_id` reads its own `signed_id`.
#[model(table_name = "accounts", callbacks)]
pub struct SgCallbackAccount {
    pub id: Id<SgCallbackAccount>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(SgCallbackAccount);

/// What the callback saw (Rails' `attr_reader :signed_id_from_callback`; a hook cannot hand a value
/// back to its caller, so the model keeps it where the test can read it).
pub static FROM_CALLBACK: Mutex<Option<String>> = Mutex::new(None);

impl Callbacks for SgCallbackAccount {
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    async fn after_write<E: Executor>(&self, op: Op, _db: &E) -> Result<()> {
        if op == Op::Create {
            let token = self.signed_id()?;
            *FROM_CALLBACK
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(token);
        }
        Ok(())
    }
}

/// `TokenForTest::User`: `users` with `has_secure_token :token` and `:auth_token, length: 36`.
#[model(table_name = "users")]
pub struct SgUser {
    pub id: Id<SgUser>,
    #[column(secure_token)]
    pub token: Option<String>,
    #[column(secure_token(length = 36))]
    pub auth_token: Option<String>,
    pub password_digest: Option<String>,
    pub recovery_password_digest: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(SgUser);

/// `Class.new(User)` over the same table: Rust has no subclass, a second model has its own name and
/// so its own token purposes.
#[model(table_name = "users")]
pub struct SgUserSub {
    pub id: Id<SgUserSub>,
    pub token: Option<String>,
    pub auth_token: Option<String>,
    pub password_digest: Option<String>,
    pub recovery_password_digest: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(SgUserSub);

/// `Class.new(User) { self.primary_key = "auth_token" }`.
#[model(table_name = "users")]
pub struct SgUserByToken {
    #[column(name = "id")]
    pub user_id: i64,
    pub token: Option<String>,
    #[primary_key]
    pub auth_token: String,
    pub password_digest: Option<String>,
    pub recovery_password_digest: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(SgUserByToken);

/// `password_digest.to_s[-(31 + 22), 10]`: the first 10 characters of the `BCrypt` salt.
fn salt(digest: Option<&str>) -> String {
    let digest = digest.unwrap_or("");
    let from = digest.len().saturating_sub(31 + 22);
    digest.chars().skip(from).take(10).collect()
}

// `generates_token_for :lookup`
token_for!(pub Lookup for SgUser = "lookup");
// `generates_token_for :password_reset, expires_in: 15.minutes { .. }`
token_for!(pub PasswordReset for SgUser = "password_reset", expires_in = Duration::from_mins(15),
    data = |user| -> String { salt(user.password_digest.as_deref()) });
// `generates_token_for :snapshot { { updated_at: updated_at } }`
token_for!(pub Snapshot for SgUser = "snapshot", data = |user| -> Option<NaiveDateTime> { user.updated_at });
// `User.generates_token_for :lookup, expires_in: 1.year` (the same name, another lifetime)
token_for!(pub LookupForAYear for SgUser = "lookup", expires_in = Duration::from_hours(8760));
// `Class.new(User) { generates_token_for :lookup }`
token_for!(pub SubLookup for SgUserSub = "lookup");
// the custom-primary-key subclass inherits `:lookup`
token_for!(pub KeyedLookup for SgUserByToken = "lookup");
// `Cpk::Book`'s `generates_token_for :test`
token_for!(pub BookTest for crate::schema::c::CpkBook = "test");
