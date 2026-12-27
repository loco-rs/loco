//! Migrations (Loco owns the schema) and the models of the clinic schedule app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateClinic;

impl Change for CreateClinic {
    fn change(&self, s: &mut Schema) {
        s.create_table("providers", |t| {
            t.id();
            t.string("name").limit(64);
            t.string("specialty").limit(24);
            t.boolean("active").default(true);
        });
        s.create_table("patients", |t| {
            t.id();
            t.string("mrn").limit(12);
            t.string("name").limit(64);
            t.string("email").limit(128).null();
            t.date("born_on");
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("mrn");
        });
        s.create_table("slots", |t| {
            t.id();
            t.bigint("provider_id");
            t.small_integer("weekday");
            t.small_integer("start_min");
            t.small_integer("end_min");
            t.unique(&["provider_id", "weekday", "start_min"][..]);
            t.foreign_key("providers").column("provider_id");
            t.check_constraint("chk_slots_weekday", "weekday BETWEEN 0 AND 6");
            t.check_constraint("chk_slots_span", "end_min > start_min");
        });
        s.create_table("appointments", |t| {
            t.id();
            t.bigint("provider_id");
            t.bigint("patient_id");
            t.timestamp("starts_at");
            t.timestamp("ends_at");
            t.string("status").limit(10).default("booked");
            t.string("reason").limit(64).null();
            t.timestamp("cancelled_at").null();
            t.string("cancel_reason").limit(64).null();
            t.timestamp("created_at");
            t.foreign_key("providers").column("provider_id");
            t.foreign_key("patients").column("patient_id");
            t.check_constraint(
                "chk_appt_status",
                "status IN ('booked','completed','cancelled','no_show')",
            );
            t.check_constraint("chk_appt_span", "ends_at > starts_at");
            t.index(&["provider_id", "starts_at"][..])
                .unique()
                .name("ux_appt_live_slot")
                .where_("status <> 'cancelled'");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_clinic", CreateClinic),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Provider {
    pub id: Id<Provider>,
    pub name: String,
    pub specialty: String,
    pub active: bool,
}

#[model]
#[has_many(appointments: Appointment, foreign_key = patient_id)]
pub struct Patient {
    pub id: Id<Patient>,
    pub mrn: String,
    pub name: String,
    pub email: Option<String>,
    pub born_on: Date,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Slot {
    pub id: Id<Slot>,
    pub provider_id: i64,
    pub weekday: i16,
    pub start_min: i16,
    pub end_min: i16,
}

#[model]
pub struct Appointment {
    pub id: Id<Appointment>,
    pub provider_id: i64,
    pub patient_id: i64,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub status: String,
    pub reason: Option<String>,
    pub cancelled_at: Option<Timestamp>,
    pub cancel_reason: Option<String>,
    pub created_at: Timestamp,
}
