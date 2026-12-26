//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateEvents;

impl Change for CreateEvents {
    fn change(&self, s: &mut Schema) {
        s.create_table("events", |t| {
            t.id();
            t.string("name").limit(20);
            t.timestamp("at").precision(6).null();
            t.timestamp("at3").precision(3).null();
            t.timestamp("at0").precision(0).null();
            t.date("day").null();
            t.time("clock").precision(6).null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_events", CreateEvents),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Event {
    pub id: Id<Event>,
    pub name: String,
    pub at: Option<Timestamp>,
    #[column(precision = 3)]
    pub at3: Option<Timestamp>,
    #[column(precision = 0)]
    pub at0: Option<Timestamp>,
    pub day: Option<Date>,
    #[column(precision = 6)]
    pub clock: Option<Time>,
}
