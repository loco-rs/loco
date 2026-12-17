//! Migrations (Loco owns the schema, CONVENTIONS section 7) and the models for commerce.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCommerce;

impl Change for CreateCommerce {
    fn change(&self, s: &mut Schema) {
        s.create_table("customers", |t| {
            t.id();
            t.string("email").limit(255);
            t.string("first_name").limit(100).null();
            t.string("last_name").limit(100).null();
            t.string("phone").limit(32).null();
            t.boolean("accepts_marketing").default(false);
            t.bigint("default_address_id").null();
            t.integer("orders_count").default(0);
            t.decimal("total_spent", 14, 2).default(0);
            t.timestamps();
            t.index(["email"])
                .unique()
                .expression("lower(email)")
                .name("ux_customers_lower_email");
        });
        s.create_table("addresses", |t| {
            t.id();
            t.bigint("customer_id").null();
            t.string("name").limit(200);
            t.string("line1").limit(255);
            t.string("line2").limit(255).null();
            t.string("city").limit(100);
            t.string("region").limit(100).null();
            t.string("postal_code").limit(20).null();
            t.string("country_code").limit(2);
            t.timestamps();
            t.index(["customer_id"]);
            t.foreign_key("customers")
                .column("customer_id")
                .on_delete(OnDelete::Cascade);
        });
        s.add_foreign_key("customers", "addresses")
            .column("default_address_id")
            .on_delete(OnDelete::SetNull);
        s.create_table("products", |t| {
            t.id();
            t.string("handle").limit(255);
            t.string("title").limit(255);
            t.text("description").null();
            t.string("status").limit(16).default("draft");
            t.string("vendor").limit(100).null();
            t.string("product_type").limit(100).null();
            t.decimal("price", 12, 2);
            t.integer("compare_at_price_cents").null();
            t.string("tax_code").limit(20).null();
            t.jsonb("metadata").null();
            t.timestamp("published_at").null();
            t.integer("lock_version").default(0);
            t.timestamps();
            t.unique("handle");
            t.check_constraint("chk_products_price", "price >= 0");
            t.check_constraint(
                "chk_products_status",
                "status IN ('draft','active','archived')",
            );
        });
        s.create_table("variants", |t| {
            t.id();
            t.bigint("product_id");
            t.string("sku").limit(64);
            t.string("title").limit(255).default("Default");
            t.decimal("price_override", 12, 2).null();
            t.integer("position").default(1);
            t.integer("weight_grams").null();
            t.string("barcode").limit(32).null();
            t.timestamp("discontinued_at").null();
            t.timestamps();
            t.unique("sku");
            t.unique(&["product_id", "position"][..])
                .name("ux_variants_position");
            t.foreign_key("products")
                .column("product_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("warehouses", |t| {
            t.id();
            t.string("code").limit(16);
            t.string("name").limit(100);
            t.string("country_code").limit(2);
            t.boolean("active").default(true);
            t.small_integer("priority").default(100);
            t.timestamps();
            t.unique("code");
        });
        s.create_table("inventory_levels", |t| {
            t.id();
            t.bigint("variant_id");
            t.bigint("warehouse_id");
            t.integer("on_hand").default(0);
            t.integer("reserved").default(0);
            t.timestamp("updated_at");
            t.unique(&["variant_id", "warehouse_id"][..])
                .name("ux_levels_variant_warehouse");
            t.foreign_key("variants")
                .column("variant_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("warehouses")
                .column("warehouse_id")
                .on_delete(OnDelete::Restrict);
            t.check_constraint("chk_levels_on_hand", "on_hand >= 0");
            t.check_constraint(
                "chk_levels_reserved",
                "reserved >= 0 AND reserved <= on_hand",
            );
        });
        s.create_table("discount_codes", |t| {
            t.id();
            t.string("code").limit(32);
            t.string("kind").limit(16);
            t.decimal("percent_off", 5, 2).null();
            t.decimal("amount_off", 12, 2).null();
            t.decimal("minimum_subtotal", 12, 2).null();
            t.integer("usage_limit").null();
            t.integer("times_used").default(0);
            t.timestamp("starts_at");
            t.timestamp("ends_at").null();
            t.timestamps();
            t.index(["code"]).unique().expression("lower(code)").name("ux_discount_codes_lower_code");
            t.check_constraint("chk_discount_kind", "kind IN ('percent','fixed')");
            t.check_constraint(
                "chk_discount_usage",
                "usage_limit IS NULL OR times_used <= usage_limit",
            );
            t.check_constraint(
                "chk_discount_shape",
                "(kind = 'percent' AND percent_off IS NOT NULL AND amount_off IS NULL) OR (kind = 'fixed' AND amount_off IS NOT NULL AND percent_off IS NULL)",
            );
        });
        s.create_table("orders", |t| {
            t.id();
            t.string("number").limit(20);
            t.bigint("customer_id").null();
            t.string("email").limit(255);
            t.string("status").limit(24).default("pending");
            t.string("currency").limit(3).default("USD");
            t.decimal("subtotal", 12, 2).default(0);
            t.decimal("discount_total", 12, 2).default(0);
            t.decimal("shipping_total", 12, 2).default(0);
            t.decimal("tax_total", 12, 2).default(0);
            t.decimal("total", 12, 2).default(0);
            t.decimal("refunded_total", 12, 2).default(0);
            t.string("idempotency_key").limit(64).null();
            t.bigint("shipping_address_id").null();
            t.text("note").null();
            t.timestamp("placed_at").null();
            t.timestamp("cancelled_at").null();
            t.integer("lock_version").default(0);
            t.timestamps();
            t.unique("number");
            t.unique("idempotency_key");
            t.index(["customer_id", "placed_at"]);
            t.index(["status", "placed_at"]);
            t.foreign_key("customers").column("customer_id").on_delete(OnDelete::SetNull);
            t.foreign_key("addresses").column("shipping_address_id").on_delete(OnDelete::SetNull);
            t.check_constraint(
                "chk_orders_status",
                "status IN ('pending','paid','fulfilled','cancelled','refunded','partially_refunded')",
            );
        });
        s.create_table("stock_movements", |t| {
            t.id();
            t.bigint("inventory_level_id");
            t.integer("delta");
            t.string("reason").limit(16);
            t.bigint("order_id").null();
            t.string("note").limit(255).null();
            t.timestamp("created_at");
            t.index(["inventory_level_id", "created_at", "id"]);
            t.index(["order_id"]);
            t.foreign_key("inventory_levels")
                .column("inventory_level_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("orders")
                .column("order_id")
                .on_delete(OnDelete::SetNull);
            t.check_constraint("chk_movements_delta", "delta <> 0");
            t.check_constraint(
                "chk_movements_reason",
                "reason IN ('receive','reserve','release','ship','adjust','return')",
            );
        });
        s.create_table("line_items", |t| {
            t.id();
            t.bigint("order_id");
            t.bigint("variant_id").null();
            t.string("sku").limit(64);
            t.string("title").limit(255);
            t.integer("quantity");
            t.decimal("unit_price", 12, 2);
            t.decimal("discount_amount", 12, 2).default(0);
            t.decimal("tax_rate", 7, 6).default(0);
            t.decimal("line_total", 12, 2);
            t.decimal("tax_amount", 12, 2).default(0);
            t.timestamps();
            t.index(["order_id"]);
            t.index(["variant_id"]);
            t.foreign_key("orders")
                .column("order_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("variants")
                .column("variant_id")
                .on_delete(OnDelete::SetNull);
            t.check_constraint("chk_line_items_quantity", "quantity > 0");
        });
        s.create_table("payments", |t| {
            t.id();
            t.bigint("order_id");
            t.string("kind").limit(16);
            t.string("status").limit(16);
            t.decimal("amount", 12, 2);
            t.string("gateway").limit(32);
            t.string("gateway_ref").limit(64).null();
            t.string("error_code").limit(64).null();
            t.bigint("parent_payment_id").null();
            t.timestamps();
            t.unique("gateway_ref");
            t.index(["order_id"]);
            t.foreign_key("orders")
                .column("order_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("payments")
                .column("parent_payment_id")
                .on_delete(OnDelete::Restrict);
            t.check_constraint("chk_payments_amount", "amount >= 0");
            t.check_constraint(
                "chk_payments_kind",
                "kind IN ('authorization','capture','refund','void')",
            );
            t.check_constraint(
                "chk_payments_status",
                "status IN ('pending','succeeded','failed')",
            );
        });
        s.create_table("order_discounts", |t| {
            t.bigint("order_id");
            t.bigint("discount_code_id");
            t.decimal("amount", 12, 2);
            t.primary_key(["order_id", "discount_code_id"]);
            t.foreign_key("orders")
                .column("order_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("discount_codes")
                .column("discount_code_id")
                .on_delete(OnDelete::Restrict);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_commerce", CreateCommerce),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Customer {
    pub id: Id<Customer>,
    pub email: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub phone: Option<String>,
    pub accepts_marketing: bool,
    pub default_address_id: Option<i64>,
    pub orders_count: i32,
    #[column(decimal(14, 2))]
    pub total_spent: Decimal,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(customer: Customer)]
pub struct Address {
    pub id: Id<Address>,
    pub customer_id: Option<Id<Customer>>,
    pub name: String,
    pub line1: String,
    pub line2: Option<String>,
    pub city: String,
    pub region: Option<String>,
    pub postal_code: Option<String>,
    pub country_code: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Product {
    pub id: Id<Product>,
    pub handle: String,
    pub title: String,
    pub description: Option<String>,
    pub status: String,
    pub vendor: Option<String>,
    pub product_type: Option<String>,
    #[column(decimal(12, 2))]
    pub price: Decimal,
    pub compare_at_price_cents: Option<i32>,
    pub tax_code: Option<String>,
    pub published_at: Option<Timestamp>,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(product: Product)]
pub struct Variant {
    pub id: Id<Variant>,
    pub product_id: Id<Product>,
    pub sku: String,
    pub title: String,
    #[column(decimal(12, 2))]
    pub price_override: Option<Decimal>,
    pub position: i32,
    pub weight_grams: Option<i32>,
    pub barcode: Option<String>,
    pub discontinued_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Derived-table shape for step 02: stock per variant (a subquery, never a table).
#[model(table_name = "variant_stock")]
pub struct Stock {
    #[primary_key]
    pub variant: Id<Variant>,
    pub available: i64,
}

#[model]
pub struct Warehouse {
    pub id: Id<Warehouse>,
    pub code: String,
    pub name: String,
    pub country_code: String,
    pub active: bool,
    pub priority: i16,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "inventory_levels")]
#[belongs_to(variant: Variant)]
#[belongs_to(warehouse: Warehouse)]
pub struct InventoryLevel {
    pub id: Id<InventoryLevel>,
    pub variant_id: Id<Variant>,
    pub warehouse_id: Id<Warehouse>,
    pub on_hand: i32,
    pub reserved: i32,
    pub updated_at: Timestamp,
}

#[model(table_name = "stock_movements")]
#[belongs_to(inventory_level: InventoryLevel)]
pub struct StockMovement {
    pub id: Id<StockMovement>,
    pub inventory_level_id: Id<InventoryLevel>,
    pub delta: i32,
    pub reason: String,
    pub order_id: Option<Id<Order>>,
    pub note: Option<String>,
    pub created_at: Timestamp,
}

#[model]
pub struct DiscountCode {
    pub id: Id<DiscountCode>,
    pub code: String,
    pub kind: String,
    #[column(decimal(5, 2))]
    pub percent_off: Option<Decimal>,
    #[column(decimal(12, 2))]
    pub amount_off: Option<Decimal>,
    #[column(decimal(12, 2))]
    pub minimum_subtotal: Option<Decimal>,
    pub usage_limit: Option<i32>,
    pub times_used: i32,
    pub starts_at: Timestamp,
    pub ends_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(customer: Customer)]
pub struct Order {
    pub id: Id<Order>,
    pub number: String,
    pub customer_id: Option<Id<Customer>>,
    pub email: String,
    pub status: String,
    pub currency: String,
    #[column(decimal(12, 2))]
    pub subtotal: Decimal,
    #[column(decimal(12, 2))]
    pub discount_total: Decimal,
    #[column(decimal(12, 2))]
    pub shipping_total: Decimal,
    #[column(decimal(12, 2))]
    pub tax_total: Decimal,
    #[column(decimal(12, 2))]
    pub total: Decimal,
    #[column(decimal(12, 2))]
    pub refunded_total: Decimal,
    pub idempotency_key: Option<String>,
    pub shipping_address_id: Option<i64>,
    pub note: Option<String>,
    pub placed_at: Option<Timestamp>,
    pub cancelled_at: Option<Timestamp>,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "line_items")]
#[belongs_to(order: Order)]
#[belongs_to(variant: Variant)]
pub struct LineItem {
    pub id: Id<LineItem>,
    pub order_id: Id<Order>,
    pub variant_id: Option<Id<Variant>>,
    pub sku: String,
    pub title: String,
    pub quantity: i32,
    #[column(decimal(12, 2))]
    pub unit_price: Decimal,
    #[column(decimal(12, 2))]
    pub discount_amount: Decimal,
    #[column(decimal(7, 6))]
    pub tax_rate: Decimal,
    #[column(decimal(12, 2))]
    pub line_total: Decimal,
    #[column(decimal(12, 2))]
    pub tax_amount: Decimal,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
#[belongs_to(order: Order)]
pub struct Payment {
    pub id: Id<Payment>,
    pub order_id: Id<Order>,
    pub kind: String,
    pub status: String,
    #[column(decimal(12, 2))]
    pub amount: Decimal,
    pub gateway: String,
    pub gateway_ref: Option<String>,
    pub error_code: Option<String>,
    pub parent_payment_id: Option<Id<Payment>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "order_discounts", primary_key = (order_id, discount_code_id))]
#[belongs_to(order: Order)]
#[belongs_to(discount_code: DiscountCode)]
pub struct OrderDiscount {
    pub order_id: Id<Order>,
    pub discount_code_id: Id<DiscountCode>,
    #[column(decimal(12, 2))]
    pub amount: Decimal,
}
