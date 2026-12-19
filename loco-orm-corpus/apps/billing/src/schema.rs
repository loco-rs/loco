//! Migrations (CONVENTIONS section 7) and models for the billing app.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateBilling;

impl Change for CreateBilling {
    fn change(&self, s: &mut Schema) {
        s.create_table("plans", |t| {
            t.id();
            t.string("code").limit(32);
            t.string("name").limit(64);
            t.decimal("price", 12, 2);
            t.decimal("usage_unit_price", 12, 4).null();
            t.decimal("included_units", 14, 3).default(0);
            t.boolean("active").default(true);
            t.timestamp("created_at");
            t.unique("code");
            t.check_constraint("plans_price_nonneg", "price >= 0");
            t.check_constraint(
                "plans_unit_price_pos",
                "usage_unit_price IS NULL OR usage_unit_price > 0",
            );
            t.check_constraint("plans_included_nonneg", "included_units >= 0");
        });
        s.create_table("tenants", |t| {
            t.id();
            t.string("slug").limit(32);
            t.string("name").limit(128);
            t.string("status").limit(10).default("active");
            t.char("billing_currency", 3).default("USD");
            t.integer("lock_version").default(0);
            t.timestamp("deleted_at").null();
            t.timestamps();
            t.unique("slug").name("ux_tenants_slug");
            t.check_constraint("tenants_status", "status IN ('active','suspended')");
        });
        s.create_table("subscriptions", |t| {
            t.id();
            t.bigint("tenant_id");
            t.bigint("plan_id");
            t.string("status").limit(10);
            t.integer("seats");
            t.date("period_start");
            t.date("period_end");
            t.timestamp("canceled_at").null();
            t.integer("lock_version").default(0);
            t.timestamps();
            t.foreign_key("tenants").column("tenant_id");
            t.foreign_key("plans").column("plan_id");
            t.index("plan_id");
            t.unique("tenant_id")
                .where_("status <> 'canceled'")
                .name("ux_subscriptions_live");
            t.check_constraint(
                "subscriptions_status",
                "status IN ('trialing','active','past_due','canceled')",
            );
            t.check_constraint("subscriptions_seats", "seats > 0");
            t.check_constraint("subscriptions_period", "period_end >= period_start");
        });
        s.create_table("invoices", |t| {
            t.id();
            t.bigint("tenant_id");
            t.bigint("subscription_id").null();
            t.string("number").limit(32);
            t.string("status").limit(8);
            t.date("period_start");
            t.date("period_end");
            t.decimal("subtotal", 12, 2);
            t.decimal("tax", 12, 2);
            t.decimal("total", 12, 2);
            t.decimal("amount_paid", 12, 2).default(0);
            t.timestamp("issued_at").null();
            t.date("due_on").null();
            t.timestamp("created_at");
            t.foreign_key("tenants").column("tenant_id");
            t.foreign_key("subscriptions").column("subscription_id");
            t.unique(["tenant_id", "number"]).name("ux_invoices_number");
            t.unique(["tenant_id", "id"]).name("ux_invoices_tenant_id");
            t.check_constraint(
                "invoices_status",
                "status IN ('draft','open','paid','void')",
            );
            t.check_constraint("invoices_total_nonneg", "total >= 0");
            t.check_constraint(
                "invoices_paid_range",
                "amount_paid >= 0 AND amount_paid <= total",
            );
        });
        s.create_table("invoice_items", |t| {
            t.id();
            t.bigint("tenant_id");
            t.bigint("invoice_id");
            t.string("kind").limit(10);
            t.string("description").limit(255);
            t.decimal("quantity", 14, 3);
            t.decimal("unit_price", 12, 4);
            t.decimal("amount", 12, 2);
            t.timestamp("created_at");
            t.foreign_key("tenants").column("tenant_id");
            t.foreign_key("invoices")
                .column(["tenant_id", "invoice_id"])
                .primary_key(["tenant_id", "id"]);
            t.index(["tenant_id", "invoice_id"]);
            t.check_constraint(
                "invoice_items_kind",
                "kind IN ('plan','proration','usage','credit','adjustment')",
            );
        });
        s.create_table("usage_events", |t| {
            t.id();
            t.bigint("tenant_id");
            t.bigint("subscription_id");
            t.string("metric").limit(32);
            t.decimal("quantity", 14, 3);
            t.timestamp("occurred_at");
            t.string("idempotency_key").limit(64).null();
            t.foreign_key("tenants").column("tenant_id");
            t.foreign_key("subscriptions").column("subscription_id");
            t.index(["tenant_id", "metric", "occurred_at"]);
            t.unique(["tenant_id", "idempotency_key"])
                .name("ux_usage_key");
            t.check_constraint("usage_events_quantity_pos", "quantity > 0");
        });
        s.create_table("payments", |t| {
            t.id();
            t.bigint("tenant_id");
            t.bigint("invoice_id");
            t.decimal("amount", 12, 2);
            t.string("method").limit(10);
            t.timestamp("received_at");
            t.timestamp("created_at");
            t.foreign_key("tenants").column("tenant_id");
            t.foreign_key("invoices").column("invoice_id");
            t.index(["tenant_id", "invoice_id"]);
            t.check_constraint("payments_amount_pos", "amount > 0");
            t.check_constraint("payments_method", "method IN ('card','bank','credit')");
        });
        s.create_table("credits", |t| {
            t.id();
            t.bigint("tenant_id");
            t.decimal("amount", 12, 2);
            t.string("reason").limit(64);
            t.timestamp("created_at");
            t.foreign_key("tenants").column("tenant_id");
            t.index(["tenant_id", "created_at"]);
            t.check_constraint("credits_amount_nonzero", "amount <> 0");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_billing", CreateBilling),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Plan {
    pub id: Id<Plan>,
    pub code: String,
    pub name: String,
    #[column(decimal(12, 2))]
    pub price: Decimal,
    #[column(decimal(12, 4))]
    pub usage_unit_price: Option<Decimal>,
    #[column(decimal(14, 3), default)]
    pub included_units: Decimal,
    #[column(default)]
    pub active: bool,
    pub created_at: Timestamp,
}

#[model]
pub struct Tenant {
    pub id: Id<Tenant>,
    pub slug: String,
    pub name: String,
    #[column(default)]
    pub status: String,
    #[column(default)]
    pub billing_currency: String,
    #[lock_version]
    pub lock_version: i32,
    #[soft_delete]
    pub deleted_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Subscription {
    pub id: Id<Subscription>,
    pub tenant_id: Id<Tenant>,
    pub plan_id: Id<Plan>,
    pub status: String,
    pub seats: i32,
    pub period_start: Date,
    pub period_end: Date,
    pub canceled_at: Option<Timestamp>,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Invoice {
    pub id: Id<Invoice>,
    pub tenant_id: Id<Tenant>,
    pub subscription_id: Option<Id<Subscription>>,
    pub number: String,
    pub status: String,
    pub period_start: Date,
    pub period_end: Date,
    #[column(decimal(12, 2))]
    pub subtotal: Decimal,
    #[column(decimal(12, 2))]
    pub tax: Decimal,
    #[column(decimal(12, 2))]
    pub total: Decimal,
    #[column(decimal(12, 2), default)]
    pub amount_paid: Decimal,
    pub issued_at: Option<Timestamp>,
    pub due_on: Option<Date>,
    pub created_at: Timestamp,
}

#[model(table_name = "invoice_items")]
pub struct InvoiceItem {
    pub id: Id<InvoiceItem>,
    pub tenant_id: Id<Tenant>,
    pub invoice_id: Id<Invoice>,
    pub kind: String,
    pub description: String,
    #[column(decimal(14, 3))]
    pub quantity: Decimal,
    #[column(decimal(12, 4))]
    pub unit_price: Decimal,
    #[column(decimal(12, 2))]
    pub amount: Decimal,
    pub created_at: Timestamp,
}

#[model(table_name = "usage_events")]
pub struct UsageEvent {
    pub id: Id<UsageEvent>,
    pub tenant_id: Id<Tenant>,
    pub subscription_id: Id<Subscription>,
    pub metric: String,
    #[column(decimal(14, 3))]
    pub quantity: Decimal,
    pub occurred_at: Timestamp,
    pub idempotency_key: Option<String>,
}

#[model]
pub struct Payment {
    pub id: Id<Payment>,
    pub tenant_id: Id<Tenant>,
    pub invoice_id: Id<Invoice>,
    #[column(decimal(12, 2))]
    pub amount: Decimal,
    pub method: String,
    pub received_at: Timestamp,
    pub created_at: Timestamp,
}

#[model]
pub struct Credit {
    pub id: Id<Credit>,
    pub tenant_id: Id<Tenant>,
    #[column(decimal(12, 2))]
    pub amount: Decimal,
    pub reason: String,
    pub created_at: Timestamp,
}
