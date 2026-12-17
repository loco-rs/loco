//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePayments;

impl Change for CreatePayments {
    fn change(&self, s: &mut Schema) {
        s.create_table("currencies", |t| {
            t.string("code").limit(3);
            t.integer("exponent");
            t.primary_key("code");
        });
        s.create_table("fx_rates", |t| {
            t.id();
            t.string("currency").limit(3);
            t.date("as_of");
            t.decimal("usd_per_unit", 18, 8);
            t.unique(&["currency", "as_of"][..]);
            t.foreign_key("currencies")
                .column("currency")
                .primary_key("code");
            t.check_constraint("chk_fx_rate_positive", "usd_per_unit > 0");
        });
        s.create_table("payments", |t| {
            t.id();
            t.string("reference").limit(32);
            t.string("merchant").limit(32);
            t.string("currency").limit(3);
            t.decimal("amount", 18, 4);
            t.decimal("captured", 18, 4).default(0);
            t.string("status").limit(12);
            t.date("placed_on");
            t.unique("reference");
            t.foreign_key("currencies")
                .column("currency")
                .primary_key("code");
            t.check_constraint("chk_pay_amount", "amount > 0");
            t.check_constraint("chk_pay_captured", "captured >= 0 AND captured <= amount");
        });
        s.create_table("captures", |t| {
            t.id();
            t.bigint("payment_id");
            t.string("idem_key").limit(40);
            t.decimal("amount", 18, 4);
            t.timestamp("created_at");
            t.unique("idem_key");
            t.index("payment_id");
            t.foreign_key("payments").column("payment_id");
            t.check_constraint("chk_cap_amount", "amount > 0");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_payments", CreatePayments),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Currency {
    #[primary_key]
    pub code: String,
    pub exponent: i32,
}

#[model(table_name = "fx_rates")]
pub struct FxRate {
    pub id: Id<FxRate>,
    pub currency: String,
    pub as_of: Date,
    pub usd_per_unit: Decimal,
}

#[model]
#[has_many(captures: Capture)]
pub struct Payment {
    pub id: Id<Payment>,
    pub reference: String,
    pub merchant: String,
    pub currency: String,
    pub amount: Decimal,
    pub captured: Decimal,
    pub status: String,
    pub placed_on: Date,
}

#[model]
#[belongs_to(payment: Payment)]
pub struct Capture {
    pub id: Id<Capture>,
    pub payment_id: Id<Payment>,
    pub idem_key: String,
    pub amount: Decimal,
    pub created_at: Timestamp,
}

/// The shape of the "newest rate per currency" derived table.
#[model(table_name = "latest", primary_key = none)]
pub struct Latest {
    pub currency: String,
    pub usd_per_unit: Decimal,
    pub rn: i64,
}
