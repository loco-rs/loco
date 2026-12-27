//! Attrassign (D1915): migrations and the model for attribute assignment, dirty reads and partial records.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAttrassign;

impl Change for CreateAttrassign {
    fn change(&self, s: &mut Schema) {
        s.create_table("accounts", |t| {
            t.id();
            t.string("name").limit(30);
            t.string("email").limit(40).null();
            t.string("nickname").limit(20).null();
            t.string("bio").limit(60).null();
            t.integer("age").null();
            t.boolean("active").default(true);
            t.integer("score").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000006, "create_attrassign", CreateAttrassign),
    )
    .up()
    .await
    .expect("migrate");
}

/// The column defaults (Rails reads them from the schema: `Account.new.score` is 0).
fn yes() -> bool {
    true
}
fn zero() -> i32 {
    0
}

#[derive(serde::Serialize)]
#[model]
pub struct Account {
    pub id: Id<Account>,
    pub name: String,
    pub email: Option<String>,
    pub nickname: Option<String>,
    pub bio: Option<String>,
    pub age: Option<i32>,
    #[column(default, initial = yes)]
    pub active: bool,
    #[column(default, initial = zero)]
    pub score: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
