//! Migrations (Loco owns the schema, CONVENTIONS section 7) and the models for the auction app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAuction;

impl Change for CreateAuction {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("name").limit(64);
            t.integer("bids_count").default(0);
            t.timestamps();
        });
        s.create_table("auctions", |t| {
            t.id();
            t.bigint("seller_id");
            t.string("title").limit(128);
            t.bigint("start_price_cents");
            t.bigint("reserve_price_cents").null();
            t.bigint("current_price_cents");
            t.bigint("high_bidder_id").null();
            t.datetime("ends_at");
            t.string("status").limit(16).default("open");
            t.integer("bids_count").default(0);
            t.integer("watchers_count").default(0);
            t.integer("lock_version").default(0);
            t.timestamps();
            t.index(&["status", "ends_at"][..]).name("ix_auctions_due");
            t.foreign_key("users").column("seller_id");
            t.check_constraint("chk_auctions_status", "status IN ('open','sold','unsold')");
        });
        s.create_table("bids", |t| {
            t.id();
            t.bigint("auction_id");
            t.bigint("bidder_id");
            t.bigint("amount_cents");
            t.timestamp("created_at");
            t.index(&["auction_id", "amount_cents"][..])
                .name("ix_bids_auction_amount");
            t.unique(&["auction_id", "amount_cents"][..])
                .name("ux_bids_auction_amount");
            t.foreign_key("auctions")
                .column("auction_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users").column("bidder_id");
        });
        s.create_table("watchings", |t| {
            t.bigint("auction_id");
            t.bigint("user_id");
            t.primary_key(&["auction_id", "user_id"][..]);
            t.foreign_key("auctions")
                .column("auction_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("users")
                .column("user_id")
                .on_delete(OnDelete::Cascade);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_auction", CreateAuction),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(auctions: Auction, foreign_key = seller_id)]
#[has_many(bids: Bid, foreign_key = bidder_id, counter_cache = bids_count)]
pub struct User {
    pub id: Id<User>,
    pub name: String,
    pub bids_count: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(seller: User, foreign_key = seller_id)]
#[has_many(bids: Bid, foreign_key = auction_id, counter_cache = bids_count)]
#[has_many(watchings: Watching, foreign_key = auction_id, counter_cache = watchers_count)]
#[has_many(watchers: User, through = watchings, source = user)]
pub struct Auction {
    pub id: Id<Auction>,
    pub seller_id: Id<User>,
    pub title: String,
    pub start_price_cents: i64,
    pub reserve_price_cents: Option<i64>,
    pub current_price_cents: i64,
    pub high_bidder_id: Option<Id<User>>,
    pub ends_at: NaiveDateTime,
    pub status: String,
    pub bids_count: i32,
    pub watchers_count: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(auction: Auction, foreign_key = auction_id, counter_cache = bids_count)]
#[belongs_to(bidder: User, foreign_key = bidder_id, counter_cache = bids_count)]
pub struct Bid {
    pub id: Id<Bid>,
    pub auction_id: Id<Auction>,
    pub bidder_id: Id<User>,
    pub amount_cents: i64,
    pub created_at: Timestamp,
}

#[model(primary_key = (auction_id, user_id))]
#[belongs_to(auction: Auction, foreign_key = auction_id, counter_cache = watchers_count)]
#[belongs_to(user: User, foreign_key = user_id)]
pub struct Watching {
    pub auction_id: Id<Auction>,
    pub user_id: Id<User>,
}
