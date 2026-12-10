//! tokensx2 (D2100): signed ids and generated tokens across two models, secure tokens on create and
//! initialize. The clock is movable: steps travel in time to expire tokens.

use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::{purpose, token_for};

pub struct CreateTables;

impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("email").limit(40);
            t.string("token").limit(40);
            t.string("init_token").limit(40);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("email");
            t.unique("token");
            t.unique("init_token");
        });
        s.create_table("teams", |t| {
            t.id();
            t.string("name").limit(40);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000002, "create_tokensx2", CreateTables),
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
    #[column(secure_token(initialize))]
    pub init_token: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Team {
    pub id: Id<Team>,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

purpose!(pub Invite = "invite");
purpose!(pub Other = "other");

token_for!(pub EmailConfirmation for User = "email_confirmation", expires_in = Duration::from_secs(86_400),
    data = |user| -> String { user.email.clone() });
token_for!(pub TeamConfirmation for Team = "email_confirmation", expires_in = Duration::from_secs(86_400),
    data = |team| -> String { team.name.clone() });
token_for!(pub Forever for User = "forever", data = |user| -> String { user.email.clone() });
