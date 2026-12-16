//! Booking migrations (Loco owns the schema, CONVENTIONS section 7) and the models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateBooking;

impl Change for CreateBooking {
    fn change(&self, s: &mut Schema) {
        s.create_table("locations", |t| {
            t.id();
            t.string("name").limit(100);
            t.string("time_zone").limit(64);
            t.timestamps();
            t.unique("name");
        });
        s.create_table("resources", |t| {
            t.id();
            t.bigint("location_id");
            t.string("name").limit(100);
            t.string("kind").limit(16);
            t.boolean("active").default(true);
            t.timestamps();
            t.unique(&["location_id", "name"][..])
                .name("ux_resources_name");
            t.foreign_key("locations").column("location_id");
            t.check_constraint("chk_resources_kind", "kind IN ('room','staff','equipment')");
        });
        s.create_table("services", |t| {
            t.id();
            t.bigint("location_id");
            t.string("name").limit(100);
            t.integer("duration_minutes");
            t.integer("buffer_minutes").default(0);
            t.decimal("price", 10, 2);
            t.boolean("active").default(true);
            t.unique(&["location_id", "name"][..])
                .name("ux_services_name");
            t.foreign_key("locations").column("location_id");
            t.check_constraint(
                "chk_services_duration",
                "duration_minutes > 0 AND duration_minutes % 15 = 0",
            );
            t.check_constraint(
                "chk_services_buffer",
                "buffer_minutes >= 0 AND buffer_minutes % 15 = 0",
            );
        });
        s.create_table("weekly_hours", |t| {
            t.id();
            t.bigint("resource_id");
            t.small_integer("weekday");
            t.time("opens_at");
            t.time("closes_at");
            t.unique(&["resource_id", "weekday", "opens_at"][..])
                .name("ux_weekly_hours");
            t.foreign_key("resources")
                .column("resource_id")
                .on_delete(OnDelete::Cascade);
            t.check_constraint("chk_weekly_hours_weekday", "weekday BETWEEN 1 AND 7");
            t.check_constraint("chk_weekly_hours_closes", "closes_at > opens_at");
        });
        s.create_table("closures", |t| {
            t.id();
            t.bigint("location_id");
            t.bigint("resource_id").null();
            t.date("local_date");
            t.string("reason").limit(200);
            t.index(&["location_id", "local_date"][..])
                .name("ix_closures");
            t.foreign_key("locations").column("location_id");
            t.foreign_key("resources").column("resource_id");
        });
        s.create_table("customers", |t| {
            t.id();
            t.string("email").limit(254);
            t.string("name").limit(100);
            t.string("time_zone").limit(64).null();
            t.timestamps();
            t.unique("email");
        });
        s.create_table("series", |t| {
            t.id();
            t.string("label").limit(64).null();
            t.bigint("customer_id");
            t.bigint("resource_id");
            t.bigint("service_id");
            t.string("freq").limit(8);
            t.small_integer("interval").default(1);
            t.small_integer("weekday").null();
            t.small_integer("day_of_month").null();
            t.time("local_start_time");
            t.date("starts_on");
            t.date("until_on");
            t.timestamps();
            t.unique("label");
            t.foreign_key("customers").column("customer_id");
            t.foreign_key("resources").column("resource_id");
            t.foreign_key("services").column("service_id");
            t.check_constraint("chk_series_freq", "freq IN ('daily','weekly','monthly')");
            t.check_constraint("chk_series_interval", "\"interval\" >= 1");
            t.check_constraint("chk_series_until", "until_on >= starts_on");
        });
        s.create_table("bookings", |t| {
            t.id();
            t.bigint("resource_id");
            t.bigint("service_id");
            t.bigint("customer_id");
            t.bigint("series_id").null();
            t.timestamp("starts_at");
            t.timestamp("ends_at");
            t.date("local_date");
            t.string("status").limit(10);
            t.timestamp("hold_expires_at").null();
            t.timestamp("cancelled_at").null();
            t.decimal("price", 10, 2);
            t.text("notes").null();
            t.string("external_calendar_id").limit(128).null();
            t.integer("lock_version").default(0);
            t.timestamps();
            t.unique("external_calendar_id");
            t.index(&["resource_id", "starts_at"][..])
                .name("ix_bookings_resource_time");
            t.index(&["customer_id", "starts_at"][..])
                .name("ix_bookings_customer");
            t.index(&["resource_id", "local_date"][..])
                .name("ix_bookings_local");
            t.foreign_key("resources").column("resource_id");
            t.foreign_key("services").column("service_id");
            t.foreign_key("customers").column("customer_id");
            t.foreign_key("series")
                .column("series_id")
                .on_delete(OnDelete::SetNull);
            t.check_constraint("chk_bookings_ends", "ends_at > starts_at");
            t.check_constraint(
                "chk_bookings_status",
                "status IN ('held','confirmed','cancelled','expired','completed','no_show')",
            );
        });
        s.create_table("booking_slots", |t| {
            t.bigint("resource_id");
            t.timestamp("slot_start");
            t.bigint("booking_id");
            t.primary_key(&["resource_id", "slot_start"][..]);
            t.foreign_key("resources").column("resource_id");
            t.foreign_key("bookings")
                .column("booking_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("waitlist_entries", |t| {
            t.id();
            t.bigint("resource_id");
            t.bigint("customer_id");
            t.bigint("service_id");
            t.date("local_date");
            t.time("earliest");
            t.time("latest");
            t.integer("position");
            t.timestamp("created_at");
            t.unique(&["resource_id", "local_date", "position"][..])
                .name("ux_waitlist_position");
            t.unique(&["resource_id", "local_date", "customer_id"][..])
                .name("ux_waitlist_customer");
            t.foreign_key("resources").column("resource_id");
            t.foreign_key("customers").column("customer_id");
            t.foreign_key("services").column("service_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_booking", CreateBooking),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Location {
    pub id: Id<Location>,
    pub name: String,
    pub time_zone: String,
}

#[model]
pub struct Resource {
    pub id: Id<Resource>,
    pub location_id: i64,
    pub name: String,
    pub kind: String,
    pub active: bool,
}

#[model]
pub struct Service {
    pub id: Id<Service>,
    pub location_id: i64,
    pub name: String,
    pub duration_minutes: i32,
    pub buffer_minutes: i32,
    #[column(decimal(10, 2))]
    pub price: Decimal,
    pub active: bool,
}

#[model]
pub struct WeeklyHour {
    pub id: Id<WeeklyHour>,
    pub resource_id: i64,
    pub weekday: i16,
    pub opens_at: Time,
    pub closes_at: Time,
}

#[model]
pub struct Closure {
    pub id: Id<Closure>,
    pub location_id: i64,
    pub resource_id: Option<i64>,
    pub local_date: Date,
    pub reason: String,
}

#[model]
pub struct Customer {
    pub id: Id<Customer>,
    pub email: String,
    pub name: String,
    pub time_zone: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "series")]
pub struct Series {
    pub id: Id<Series>,
    pub label: Option<String>,
    pub customer_id: i64,
    pub resource_id: i64,
    pub service_id: i64,
    pub freq: String,
    pub interval: i16,
    pub weekday: Option<i16>,
    pub day_of_month: Option<i16>,
    pub local_start_time: Time,
    pub starts_on: Date,
    pub until_on: Date,
}

#[model]
pub struct Booking {
    pub id: Id<Booking>,
    pub resource_id: i64,
    pub service_id: i64,
    pub customer_id: i64,
    pub series_id: Option<i64>,
    pub starts_at: Timestamp,
    pub ends_at: Timestamp,
    pub local_date: Date,
    pub status: String,
    pub hold_expires_at: Option<Timestamp>,
    pub cancelled_at: Option<Timestamp>,
    #[column(decimal(10, 2))]
    pub price: Decimal,
    pub notes: Option<String>,
    pub external_calendar_id: Option<String>,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(primary_key = (resource_id, slot_start))]
pub struct BookingSlot {
    pub resource_id: i64,
    pub slot_start: Timestamp,
    pub booking_id: i64,
}

#[model(table_name = "waitlist_entries")]
pub struct WaitlistEntry {
    pub id: Id<WaitlistEntry>,
    pub resource_id: i64,
    pub customer_id: i64,
    pub service_id: i64,
    pub local_date: Date,
    pub earliest: Time,
    pub latest: Time,
    pub position: i32,
    pub created_at: Timestamp,
}
