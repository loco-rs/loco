//! Migrations (Loco owns the schema) and the models for the fleet corpus app.
//!
//! The portable tables run on both dialects. The PostgreSQL-only tables (multirange availability,
//! bookings under an exclusion constraint, text arrays, a custom `floatrange` and jsonb) come from
//! a second migration that only runs on PostgreSQL.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{ColType, Migrator};
use loco_orm::pg::*;
use loco_orm::prelude::*;
use loco_orm::Dialect;

pub struct CreateFleet;

impl Change for CreateFleet {
    fn change(&self, s: &mut Schema) {
        s.create_table("customers", |t| {
            t.id();
            t.string("name").limit(32);
            t.string("tier").limit(8);
            t.unique("name");
            t.check("chk_customers_tier", "tier IN ('standard','gold')");
        });
        s.create_table("vehicles", |t| {
            t.id();
            t.string("plate").limit(16);
            t.string("model").limit(32);
            t.string("category").limit(16);
            t.integer("seats");
            t.big_integer("daily_cents");
            t.string("status").limit(16);
            t.jsonb("specs");
            t.timestamp("created_at");
            t.unique("plate");
            t.check(
                "chk_vehicles_status",
                "status IN ('active','maintenance','retired')",
            );
            t.index(&["category", "daily_cents"][..]);
        });
        s.create_table("reservations", |t| {
            t.id();
            t.big_integer("vehicle_id");
            t.big_integer("customer_id");
            t.timestamp("starts_at");
            t.timestamp("ends_at");
            t.string("status").limit(16);
            t.big_integer("total_cents");
            t.foreign_key("vehicle_id", "vehicles", "id");
            t.foreign_key("customer_id", "customers", "id");
            t.check(
                "chk_reservations_status",
                "status IN ('held','confirmed','cancelled')",
            );
            t.index(&["vehicle_id", "starts_at"][..]);
        });
    }
}

pub struct CreateFleetPg;

impl Change for CreateFleetPg {
    fn change(&self, s: &mut Schema) {
        s.enable_extension("btree_gist");
        s.create_range_type("floatrange", ColType::Double, Some("float8mi"), None);
        s.create_table("vehicle_windows", |t| {
            t.big_integer("vehicle_id");
            t.tstzmultirange("open");
            t.primary_key(["vehicle_id"]);
            t.foreign_key("vehicle_id", "vehicles", "id");
        });
        s.create_table("bookings", |t| {
            t.id();
            t.big_integer("vehicle_id");
            t.big_integer("customer_id");
            t.tstzrange("period");
            t.foreign_key("vehicle_id", "vehicles", "id");
            t.foreign_key("customer_id", "customers", "id");
        });
        s.add_exclusion_constraint("bookings", "vehicle_id WITH =, period WITH &&")
            .using("gist")
            .name("ex_bookings_overlap");
        s.create_table("vehicle_profiles", |t| {
            t.big_integer("vehicle_id");
            t.array("tags", |e| {
                e.string();
            });
            t.composite("km_band", "floatrange");
            t.jsonb("attrs");
            t.primary_key(["vehicle_id"]);
            t.foreign_key("vehicle_id", "vehicles", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    let mut m = Migrations::new().add(20260401000001, "create_fleet", CreateFleet);
    if db.dialect() == Dialect::Postgres {
        m = m.add(20260401000002, "create_fleet_pg", CreateFleetPg);
    }
    Migrator::new(db, m).up().await.expect("migrate");
}

/// `CREATE TYPE floatrange AS RANGE (subtype = float8)`: a mileage band in kilometres.
pub struct Km;
impl CustomRangeType for Km {
    const NAME: &'static str = "floatrange";
    const MULTI_NAME: &'static str = "floatmultirange";
    type Subtype = f64;
}
pub type KmBand = PgRange<CustomRange<Km>>;

#[model]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: String,
    pub tier: String,
}

#[model]
pub struct Vehicle {
    pub id: Id<Vehicle>,
    pub plate: String,
    pub model: String,
    pub category: String,
    pub seats: i32,
    pub daily_cents: i64,
    pub status: String,
    pub specs: Json<serde_json::Value>,
    pub created_at: Timestamp,
}

#[model]
pub struct Reservation {
    pub id: Id<Reservation>,
    pub vehicle_id: Id<Vehicle>,
    pub customer_id: Id<Customer>,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub status: String,
    pub total_cents: i64,
}

/// PostgreSQL only: when a vehicle is open for hire, as one multirange.
#[model(table_name = "vehicle_windows")]
pub struct VehicleWindows {
    #[primary_key]
    pub vehicle_id: Id<Vehicle>,
    pub open: PgMultirange<Timestamp>,
}

/// PostgreSQL only: a booked period; one vehicle never has two overlapping periods.
#[model]
pub struct Booking {
    pub id: Id<Booking>,
    pub vehicle_id: Id<Vehicle>,
    pub customer_id: Id<Customer>,
    pub period: PgRange<Timestamp>,
}

/// PostgreSQL only: tags (`text[]`), the expected mileage band (`floatrange`) and jsonb attributes.
#[model(table_name = "vehicle_profiles")]
pub struct VehicleProfile {
    #[primary_key]
    pub vehicle_id: Id<Vehicle>,
    pub tags: Vec<String>,
    pub km_band: KmBand,
    pub attrs: Json<serde_json::Value>,
}
