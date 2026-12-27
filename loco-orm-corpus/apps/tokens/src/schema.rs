//! Tokens (D1868): one `users` table for `has_secure_password`, `has_secure_token`, signed ids and
//! generated tokens. The clock is movable: steps travel in time to expire tokens.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{purpose, token_for};

pub struct CreateTokens;

impl Change for CreateTokens {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("email").limit(40);
            t.string("token").limit(40);
            t.string("auth_token").limit(40);
            t.string("password_digest").limit(80).null();
            t.string("recovery_password_digest").limit(80).null();
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("email");
            t.unique("token");
            t.unique("auth_token");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_tokens", CreateTokens),
    )
    .up()
    .await
    .expect("migrate");
}

/// Seconds the clock is past the corpus instant (Rails `travel_to(NOW + n)`).
static OFFSET: AtomicI64 = AtomicI64::new(0);

/// Move the clock to `NOW + seconds`.
pub fn travel(seconds: i64) {
    OFFSET.store(seconds, Ordering::SeqCst);
}

pub struct MovableClock;

impl loco_orm::Clock for MovableClock {
    fn now(&self) -> Timestamp {
        chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2025, 1, 1, 0, 30, 0).unwrap()
            + chrono::Duration::seconds(OFFSET.load(Ordering::SeqCst))
    }
}

#[model]
pub struct User {
    pub id: Id<User>,
    pub email: String,
    #[column(secure_token)]
    pub token: String,
    #[column(secure_token(length = 36))]
    pub auth_token: String,
    #[column(secure_password(cost = 4))]
    pub password_digest: Option<String>,
    #[column(secure_password(cost = 4))]
    pub recovery_password_digest: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

purpose!(pub Invite = "invite");
purpose!(pub Other = "other");

token_for!(pub EmailConfirmation for User = "email_confirmation", expires_in = Duration::from_secs(86_400),
    data = |user| -> String { user.email.clone() });
token_for!(pub PasswordReset for User = "password_reset", expires_in = Duration::from_secs(900),
    data = |user| -> Option<String> { user.password_digest.as_ref().map(|d| d[19..29].to_owned()) });
