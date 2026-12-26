//! securepass2 (D2107): `has_secure_password` with three attributes: `password` (default reset token),
//! `recovery_password` (reset token valid for an hour) and `pin` (`reset_token: false`).

use std::sync::atomic::{AtomicI64, Ordering};

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateUsers;

impl Change for CreateUsers {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("email").limit(40);
            t.string("password_digest").limit(80).null();
            t.string("recovery_password_digest").limit(80).null();
            t.string("pin_digest").limit(80).null();
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("email");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000003, "create_securepass2", CreateUsers),
    )
    .up()
    .await
    .expect("migrate");
}

/// Seconds the clock is past the corpus instant (Rails `travel_to(NOW + n)`).
static OFFSET: AtomicI64 = AtomicI64::new(0);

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
    #[column(secure_password(cost = 4))]
    pub password_digest: Option<String>,
    #[column(secure_password(cost = 4, reset_token(expires_in = 3600)))]
    pub recovery_password_digest: Option<String>,
    #[column(secure_password(cost = 4, reset_token = false))]
    pub pin_digest: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
