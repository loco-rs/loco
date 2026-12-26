//! Migrations (CONVENTIONS section 7) and models for the rentals app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateRentals;

impl Change for CreateRentals {
    fn change(&self, s: &mut Schema) {
        s.create_table("hosts", |t| {
            t.id();
            t.string("name").limit(100);
            t.boolean("superhost").default(false);
            t.timestamps();
        });
        s.create_table("amenities", |t| {
            t.id();
            t.string("name").limit(60);
            t.string("category").limit(30);
            t.unique("name");
        });
        s.create_table("guests", |t| {
            t.id();
            t.string("name").limit(100);
            t.string("email").limit(255);
            t.timestamps();
            t.unique("email");
        });
        s.create_table("listings", |t| {
            t.id();
            t.bigint("host_id");
            t.string("title").limit(120);
            t.string("city").limit(60);
            t.text("description").null();
            t.small_integer("bedrooms");
            t.decimal("nightly_rate", 10, 2);
            t.decimal("cleaning_fee", 8, 2);
            t.integer("rating_count").default(0);
            t.integer("rating_sum").default(0);
            t.boolean("active").default(true);
            t.timestamps();
            t.foreign_key("hosts").column("host_id");
            t.index("city");
        });
        s.create_table("listing_amenities", |t| {
            t.bigint("listing_id");
            t.bigint("amenity_id");
            t.timestamp("created_at");
            t.primary_key(["listing_id", "amenity_id"]);
            t.foreign_key("listings")
                .column("listing_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("amenities")
                .column("amenity_id")
                .on_delete(OnDelete::Cascade);
            t.index("amenity_id");
        });
        s.create_table("availability_blocks", |t| {
            t.id();
            t.bigint("listing_id");
            t.date("starts_on");
            t.date("ends_on");
            t.string("kind").limit(20);
            t.string("note").limit(200).null();
            t.timestamps();
            t.foreign_key("listings")
                .column("listing_id")
                .on_delete(OnDelete::Cascade);
            t.check_constraint("block_range", "ends_on > starts_on");
            t.index("listing_id");
        });
        s.create_table("bookings", |t| {
            t.id();
            t.bigint("listing_id");
            t.bigint("guest_id");
            t.date("check_in");
            t.date("check_out");
            t.integer("nights");
            t.decimal("nightly_rate", 10, 2);
            t.decimal("deposit", 10, 2);
            t.enum_text("status", ["pending", "confirmed", "cancelled", "completed"])
                .default("pending");
            t.timestamps();
            t.foreign_key("listings").column("listing_id");
            t.foreign_key("guests").column("guest_id");
            t.check_constraint("stay_range", "check_out > check_in");
            t.index("listing_id");
        });
        s.create_table("reviews", |t| {
            t.id();
            t.bigint("booking_id");
            t.bigint("listing_id");
            t.bigint("guest_id");
            t.small_integer("rating");
            t.text("body").null();
            t.timestamps();
            t.foreign_key("bookings").column("booking_id");
            t.foreign_key("listings").column("listing_id");
            t.foreign_key("guests").column("guest_id");
            t.unique("booking_id");
            t.check_constraint("rating_range", "rating BETWEEN 1 AND 5");
            t.index("listing_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_rentals", CreateRentals),
    )
    .up()
    .await
    .expect("migrate");
}

#[db_enum(text)]
pub enum BookingStatus {
    Pending,
    Confirmed,
    Cancelled,
    Completed,
}

#[model]
#[has_many(listings: Listing)]
pub struct Host {
    pub id: Id<Host>,
    pub name: String,
    pub superhost: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[has_many(listing_amenities: ListingAmenity)]
#[has_many(listings: Listing, through = listing_amenities)]
pub struct Amenity {
    pub id: Id<Amenity>,
    pub name: String,
    pub category: String,
}

#[model]
#[has_many(bookings: Booking)]
pub struct Guest {
    pub id: Id<Guest>,
    pub name: String,
    pub email: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(host: Host)]
#[has_many(listing_amenities: ListingAmenity)]
#[has_many(amenities: Amenity, through = listing_amenities)]
#[has_many(availability_blocks: AvailabilityBlock)]
#[has_many(bookings: Booking)]
#[has_many(reviews: Review)]
pub struct Listing {
    pub id: Id<Listing>,
    pub host_id: Id<Host>,
    pub title: String,
    pub city: String,
    pub description: Option<String>,
    pub bedrooms: i16,
    #[column(decimal(10, 2))]
    pub nightly_rate: Decimal,
    #[column(decimal(8, 2))]
    pub cleaning_fee: Decimal,
    pub rating_count: i32,
    pub rating_sum: i32,
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "listing_amenities", primary_key = (listing_id, amenity_id))]
#[belongs_to(listing: Listing)]
#[belongs_to(amenity: Amenity)]
pub struct ListingAmenity {
    pub listing_id: Id<Listing>,
    pub amenity_id: Id<Amenity>,
    #[timestamp(created)]
    pub created_at: Timestamp,
}

#[model(table_name = "availability_blocks")]
#[belongs_to(listing: Listing)]
pub struct AvailabilityBlock {
    pub id: Id<AvailabilityBlock>,
    pub listing_id: Id<Listing>,
    pub starts_on: Date,
    pub ends_on: Date,
    pub kind: String,
    pub note: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(listing: Listing)]
#[belongs_to(guest: Guest)]
#[has_many(reviews: Review)]
pub struct Booking {
    pub id: Id<Booking>,
    pub listing_id: Id<Listing>,
    pub guest_id: Id<Guest>,
    pub check_in: Date,
    pub check_out: Date,
    pub nights: i32,
    #[column(decimal(10, 2))]
    pub nightly_rate: Decimal,
    #[column(decimal(10, 2))]
    pub deposit: Decimal,
    pub status: BookingStatus,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(booking: Booking)]
#[belongs_to(listing: Listing)]
#[belongs_to(guest: Guest)]
pub struct Review {
    pub id: Id<Review>,
    pub booking_id: Id<Booking>,
    pub listing_id: Id<Listing>,
    pub guest_id: Id<Guest>,
    pub rating: i16,
    pub body: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
