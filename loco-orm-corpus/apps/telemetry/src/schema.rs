//! Telemetry (KPI 16 round, D1036): migrations and models. Three tables; no database default on a timestamp.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use rust_decimal::Decimal;

pub struct CreateTelemetry;

impl Change for CreateTelemetry {
    fn change(&self, s: &mut Schema) {
        s.create_table("devices", |t| {
            t.id();
            t.string("serial").limit(40);
            t.string("name").limit(100);
            t.enum_text("kind", ["thermostat", "meter", "camera"]);
            t.string("firmware").limit(20).null();
            t.boolean("online").default(false);
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("serial");
        });
        s.create_table("readings", |t| {
            t.id();
            t.bigint("device_id");
            t.string("metric").limit(30);
            t.decimal("value", 12, 3);
            t.timestamp("recorded_at");
            t.jsonb("payload").null();
            t.timestamp("created_at");
            t.unique(&["device_id", "metric", "recorded_at"][..]);
            t.index(&["device_id", "recorded_at"][..]);
            t.foreign_key("devices")
                .column("device_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("device_states", |t| {
            t.id();
            t.bigint("device_id");
            t.decimal("last_value", 12, 3).null();
            t.timestamp("last_seen_at");
            t.integer("readings_count").default(0);
            t.timestamp("updated_at");
            t.unique("device_id");
            t.foreign_key("devices")
                .column("device_id")
                .on_delete(OnDelete::Cascade);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_telemetry", CreateTelemetry),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(readings: Reading)]
#[has_one(state: DeviceState)]
pub struct Device {
    pub id: Id<Device>,
    pub serial: String,
    pub name: String,
    pub kind: String,
    pub firmware: Option<String>,
    pub online: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(device: Device)]
pub struct Reading {
    pub id: Id<Reading>,
    pub device_id: Id<Device>,
    pub metric: String,
    pub value: Decimal,
    pub recorded_at: Timestamp,
    pub payload: Option<Json<serde_json::Value>>,
    pub created_at: Timestamp,
}

#[model(table_name = "device_states")]
#[belongs_to(device: Device)]
pub struct DeviceState {
    pub id: Id<DeviceState>,
    pub device_id: Id<Device>,
    pub last_value: Option<Decimal>,
    pub last_seen_at: Timestamp,
    pub readings_count: i32,
    pub updated_at: Timestamp,
}
