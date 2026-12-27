//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateMarketplace;

impl Change for CreateMarketplace {
    fn change(&self, s: &mut Schema) {
        s.create_table("sellers", |t| {
            t.id();
            t.string("name").limit(32);
            t.decimal("fee_rate", 6, 4);
            t.unique("name");
        });
        s.create_table("listings", |t| {
            t.id();
            t.bigint("seller_id");
            t.string("title").limit(40);
            t.decimal("price", 12, 2);
            t.decimal("weight", 8, 3);
            t.decimal("tax_rate", 5, 4);
            t.integer("stock");
            t.index("seller_id");
            t.foreign_key("sellers").column("seller_id");
            t.check_constraint("chk_listing_price", "price >= 0");
        });
        s.create_table("orders", |t| {
            t.id();
            t.bigint("listing_id");
            t.integer("qty");
            t.decimal("unit_price", 12, 2);
            t.decimal("discount", 5, 4);
            t.decimal("total", 14, 2);
            t.date("placed_on");
            t.index("listing_id");
            t.foreign_key("listings").column("listing_id");
            t.check_constraint("chk_order_qty", "qty > 0");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_marketplace", CreateMarketplace),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(listings: Listing)]
pub struct Seller {
    pub id: Id<Seller>,
    pub name: String,
    #[column(decimal(6, 4))]
    pub fee_rate: Decimal,
}

#[model]
#[belongs_to(seller: Seller)]
#[has_many(orders: Order)]
pub struct Listing {
    pub id: Id<Listing>,
    pub seller_id: Id<Seller>,
    pub title: String,
    #[column(decimal(12, 2))]
    pub price: Decimal,
    #[column(decimal(8, 3))]
    pub weight: Decimal,
    #[column(decimal(5, 4))]
    pub tax_rate: Decimal,
    pub stock: i32,
}

#[model]
#[belongs_to(listing: Listing)]
pub struct Order {
    pub id: Id<Order>,
    pub listing_id: Id<Listing>,
    pub qty: i32,
    #[column(decimal(12, 2))]
    pub unit_price: Decimal,
    #[column(decimal(5, 4))]
    pub discount: Decimal,
    #[column(decimal(14, 2))]
    pub total: Decimal,
    pub placed_on: Date,
}
