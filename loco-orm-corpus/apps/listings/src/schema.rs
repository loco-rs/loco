//! Migrations (Loco owns the schema) and the models for the listings corpus app.
//!
//! The portable tables run on both dialects. The PostgreSQL-only tables (range availability with
//! an exclusion constraint, point and box geometry) come from a second migration that only runs on
//! PostgreSQL; SQLite has no range or geometric types.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::pg::*;
use loco_orm::prelude::*;

pub struct CreateListings;

impl Change for CreateListings {
    fn change(&self, s: &mut Schema) {
        s.create_table("agents", |t| {
            t.id();
            t.string("name").limit(32);
            t.unique("name");
        });
        s.create_table("listings", |t| {
            t.id();
            t.big_integer("agent_id");
            t.string("title").limit(64);
            t.string("city").limit(32);
            t.string("kind").limit(16);
            t.integer("beds");
            t.big_integer("price_cents");
            t.double("lat");
            t.double("lon");
            t.string("status").limit(16);
            t.timestamp("listed_at");
            t.foreign_key("agent_id", "agents", "id");
            t.check(
                "chk_listings_status",
                "status IN ('active','sold','withdrawn')",
            );
            t.index(&["city", "price_cents"][..]);
        });
        s.create_table("price_history", |t| {
            t.id();
            t.big_integer("listing_id");
            t.big_integer("price_cents");
            t.timestamp("changed_at");
            t.foreign_key("listing_id", "listings", "id");
            t.index(&["listing_id", "changed_at"][..]);
        });
        s.create_table("saved_searches", |t| {
            t.id();
            t.string("owner").limit(32);
            t.string("name").limit(64);
            t.jsonb("criteria");
            t.timestamp("created_at");
            t.unique(&["owner", "name"][..]);
        });
    }
}

pub struct CreateListingsPg;

impl Change for CreateListingsPg {
    fn change(&self, s: &mut Schema) {
        s.enable_extension("btree_gist");
        s.create_table("availabilities", |t| {
            t.id();
            t.big_integer("listing_id");
            t.string("kind").limit(16);
            t.tstzrange("period");
            t.foreign_key("listing_id", "listings", "id");
        });
        s.add_exclusion_constraint("availabilities", "listing_id WITH =, period WITH &&")
            .using("gist")
            .name("ex_availabilities_overlap");
        s.create_table("listing_geo", |t| {
            t.big_integer("listing_id");
            t.point("loc");
            t.box_("area");
            t.primary_key(["listing_id"]);
            t.foreign_key("listing_id", "listings", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    let mut m = Migrations::new().add(20260401000001, "create_listings", CreateListings);
    if db.dialect() == Dialect::Postgres {
        m = m.add(20260401000002, "create_listings_pg", CreateListingsPg);
    }
    Migrator::new(db, m).up().await.expect("migrate");
}

#[model]
pub struct Agent {
    pub id: Id<Agent>,
    pub name: String,
}

#[model]
pub struct Listing {
    pub id: Id<Listing>,
    pub agent_id: Id<Agent>,
    pub title: String,
    pub city: String,
    pub kind: String,
    pub beds: i32,
    pub price_cents: i64,
    pub lat: f64,
    pub lon: f64,
    pub status: String,
    pub listed_at: Timestamp,
}

#[model(table_name = "price_history")]
pub struct PriceChange {
    pub id: Id<PriceChange>,
    pub listing_id: Id<Listing>,
    pub price_cents: i64,
    pub changed_at: Timestamp,
}

#[model(table_name = "saved_searches")]
pub struct SavedSearch {
    pub id: Id<SavedSearch>,
    pub owner: String,
    pub name: String,
    pub criteria: Json<serde_json::Value>,
    pub created_at: Timestamp,
}

/// PostgreSQL only: a listing blocked or booked for a `tstzrange`.
#[model]
pub struct Availability {
    pub id: Id<Availability>,
    pub listing_id: Id<Listing>,
    pub kind: String,
    pub period: PgRange<Timestamp>,
}

/// PostgreSQL only: where a listing is, and the box its neighbourhood covers.
#[model(table_name = "listing_geo")]
pub struct ListingGeo {
    #[primary_key]
    pub listing_id: Id<Listing>,
    pub loc: Point,
    pub area: Box2D,
}
