//! Logistics (KPI 16 round, D1038): migrations and models. Locations, legs (a directed graph),
//! shipments (state machine, optimistic lock, soft delete), events (a polymorphic subject).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use rust_decimal::Decimal;

pub struct CreateLogistics;

impl Change for CreateLogistics {
    fn change(&self, s: &mut Schema) {
        s.create_table("locations", |t| {
            t.id();
            t.string("code").limit(8);
            t.string("name").limit(60);
            t.decimal("lat", 9, 6);
            t.decimal("lng", 9, 6);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("code");
        });
        s.create_table("legs", |t| {
            t.id();
            t.big_integer("from_id");
            t.big_integer("to_id");
            t.string("mode").limit(10);
            t.integer("hours");
            t.integer("km");
            t.index(&["from_id"][..]);
            t.foreign_key("from_id", "locations", "id");
            t.foreign_key("to_id", "locations", "id");
        });
        s.create_table("shipments", |t| {
            t.id();
            t.string("tracking").limit(12);
            t.big_integer("origin_id");
            t.big_integer("destination_id");
            t.enum_text(
                "status",
                [
                    "created",
                    "picked_up",
                    "in_transit",
                    "delivered",
                    "cancelled",
                ],
            );
            t.decimal("weight_kg", 8, 2);
            t.lock_version();
            t.soft_delete();
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("tracking");
            t.foreign_key("origin_id", "locations", "id");
            t.foreign_key("destination_id", "locations", "id");
        });
        s.create_table("events", |t| {
            t.id();
            t.morph("subject");
            t.string("kind").limit(20);
            t.string("note").limit(100).null();
            t.timestamp("occurred_at");
            t.timestamp("created_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_logistics", CreateLogistics),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Location {
    pub id: Id<Location>,
    pub code: String,
    pub name: String,
    pub lat: Decimal,
    pub lng: Decimal,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Leg {
    pub id: Id<Leg>,
    pub from_id: Id<Location>,
    pub to_id: Id<Location>,
    pub mode: String,
    pub hours: i32,
    pub km: i32,
}

/// The recursive CTE of L01 to L03: where a walk from a start has got to.
#[model(table_name = "routes")]
pub struct Route {
    #[primary_key]
    pub location_id: Id<Location>,
    pub hops: i32,
    pub hours: i32,
}

/// The distinct walk of L03.
#[model(table_name = "reach")]
pub struct Reach {
    #[primary_key]
    pub location_id: Id<Location>,
}

#[model]
#[has_many(events: Event, as = subject)]
pub struct Shipment {
    pub id: Id<Shipment>,
    pub tracking: String,
    pub origin_id: Id<Location>,
    pub destination_id: Id<Location>,
    pub status: String,
    pub weight_kg: Decimal,
    #[lock_version]
    pub lock_version: i32,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Event {
    pub id: Id<Event>,
    #[polymorphic(Shipment, Location)]
    pub subject: Subject,
    pub kind: String,
    pub note: Option<String>,
    pub occurred_at: Timestamp,
    pub created_at: Timestamp,
}
