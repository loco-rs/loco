//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use serde::{Deserialize, Serialize};

pub struct CreateTicketing;

impl Change for CreateTicketing {
    fn change(&self, s: &mut Schema) {
        s.create_table("venues", |t| {
            t.id();
            t.string("name").limit(64);
        });
        s.create_table("sections", |t| {
            t.id();
            t.big_integer("venue_id");
            t.string("name").limit(32);
            t.integer("tier");
            t.foreign_key("venue_id", "venues", "id");
        });
        s.create_table("events", |t| {
            t.id();
            t.big_integer("venue_id");
            t.string("title").limit(128);
            t.timestamp("starts_at");
            t.integer("capacity");
            t.integer("sold_count").default(0);
            t.integer("lock_version").default(0);
            t.jsonb("meta");
            t.foreign_key("venue_id", "venues", "id");
        });
        s.create_table("seats", |t| {
            t.id();
            t.big_integer("event_id");
            t.big_integer("section_id");
            t.string("row_label").limit(2);
            t.integer("number");
            t.decimal("price", 8, 2);
            t.string("status").limit(8).default("open");
            t.unique(&["event_id", "section_id", "row_label", "number"][..])
                .name("ux_seats");
            t.foreign_key("event_id", "events", "id");
            t.foreign_key("section_id", "sections", "id");
            t.check("chk_seats_status", "status IN ('open','held','sold')");
        });
        s.create_table("customers", |t| {
            t.id();
            t.string("email").limit(128);
            t.string("name").limit(128);
            t.jsonb("prefs").null();
            t.timestamp("created_at");
            t.unique("email");
        });
        s.create_table("orders", |t| {
            t.id();
            t.big_integer("customer_id");
            t.big_integer("event_id");
            t.timestamp("placed_at");
            t.decimal("total", 10, 2).default(0);
            t.foreign_key("customer_id", "customers", "id");
            t.foreign_key("event_id", "events", "id");
        });
        s.create_table("tickets", |t| {
            t.id();
            t.big_integer("order_id");
            t.big_integer("seat_id");
            t.decimal("price", 8, 2);
            t.unique("seat_id");
            t.foreign_key("order_id", "orders", "id");
            t.foreign_key("seat_id", "seats", "id");
        });
        s.create_table("notes", |t| {
            t.id();
            t.morph("noteable");
            t.string("body").limit(200);
            t.timestamp("created_at");
        });
        s.create_table("section_stats", |t| {
            t.id();
            t.big_integer("event_id");
            t.big_integer("section_id");
            t.integer("views").default(0);
            t.unique(&["event_id", "section_id"][..]).name("ux_stats");
            t.foreign_key("event_id", "events", "id");
            t.foreign_key("section_id", "sections", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_ticketing", CreateTicketing),
    )
    .up()
    .await
    .expect("migrate");
}

/// Keys are alphabetical so the serialized text equals Ruby's `JSON.generate` of the same hash.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EventMeta {
    pub age: i32,
    pub doors: String,
    pub tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefs {
    pub news: bool,
    pub seat: String,
}

#[model]
#[has_many(events: Event)]
#[has_many(sections: Section)]
pub struct Venue {
    pub id: Id<Venue>,
    pub name: String,
}

#[model]
#[belongs_to(venue: Venue)]
pub struct Section {
    pub id: Id<Section>,
    pub venue_id: Id<Venue>,
    pub name: String,
    pub tier: i32,
}

#[model]
#[belongs_to(venue: Venue)]
#[has_many(seats: Seat)]
#[has_many(orders: Order)]
#[has_many(tickets: Ticket, through = orders, source = tickets)]
#[has_many(notes: Note, as = noteable)]
pub struct Event {
    pub id: Id<Event>,
    pub venue_id: Id<Venue>,
    pub title: String,
    pub starts_at: Timestamp,
    pub capacity: i32,
    pub sold_count: i32,
    #[lock_version]
    pub lock_version: i32,
    pub meta: Json<EventMeta>,
}

#[model]
#[belongs_to(event: Event)]
#[belongs_to(section: Section)]
pub struct Seat {
    pub id: Id<Seat>,
    pub event_id: Id<Event>,
    pub section_id: Id<Section>,
    pub row_label: String,
    pub number: i32,
    pub price: Decimal,
    pub status: String,
}

#[model]
#[has_many(orders: Order)]
#[has_many(tickets: Ticket, through = orders, source = tickets)]
#[has_many(notes: Note, as = noteable)]
pub struct Customer {
    pub id: Id<Customer>,
    pub email: String,
    pub name: String,
    pub prefs: Option<Json<Prefs>>,
    pub created_at: Timestamp,
}

#[model]
#[belongs_to(customer: Customer)]
#[belongs_to(event: Event)]
#[has_many(tickets: Ticket)]
#[has_many(notes: Note, as = noteable)]
pub struct Order {
    pub id: Id<Order>,
    pub customer_id: Id<Customer>,
    pub event_id: Id<Event>,
    pub placed_at: Timestamp,
    pub total: Decimal,
}

#[model]
#[belongs_to(order: Order)]
#[belongs_to(seat: Seat)]
pub struct Ticket {
    pub id: Id<Ticket>,
    pub order_id: Id<Order>,
    pub seat_id: Id<Seat>,
    pub price: Decimal,
}

#[model]
pub struct Note {
    pub id: Id<Note>,
    #[polymorphic(Event, Customer, Order)]
    pub noteable: Noteable,
    pub body: String,
    pub created_at: Timestamp,
}

#[model(table_name = "section_stats")]
pub struct SectionStat {
    pub id: Id<SectionStat>,
    pub event_id: Id<Event>,
    pub section_id: Id<Section>,
    pub views: i32,
}
