//! Migrations and models for the warehouse workload (written from the guide).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateWarehouse;

impl Change for CreateWarehouse {
    fn change(&self, s: &mut Schema) {
        s.create_table("warehouses", |t| {
            t.id();
            t.string("code").limit(8);
            t.string("name").limit(64);
            t.string("region").limit(16);
            t.unique("code");
        });
        s.create_table("products", |t| {
            t.id();
            t.string("sku").limit(12);
            t.string("name").limit(64);
            t.decimal("unit_cost", 10, 2);
            t.integer("reorder_point").default(0);
            t.boolean("perishable").default(false);
            t.integer("lock_version").default(0);
            t.unique("sku");
        });
        s.create_table("stock_levels", |t| {
            t.big_integer("warehouse_id");
            t.big_integer("product_id");
            t.integer("on_hand");
            t.integer("reserved").default(0);
            t.integer("lock_version").default(0);
            t.primary_key(&["warehouse_id", "product_id"][..]);
            t.foreign_key("warehouse_id", "warehouses", "id");
            t.foreign_key("product_id", "products", "id");
            t.check("chk_stock_on_hand", "on_hand >= 0");
            t.check(
                "chk_stock_reserved",
                "reserved >= 0 AND reserved <= on_hand",
            );
        });
        s.create_table("transfers", |t| {
            t.id();
            t.big_integer("from_wh_id");
            t.big_integer("to_wh_id");
            t.string("status").limit(10).default("draft");
            t.timestamp("created_at");
            t.timestamp("received_at").null();
            t.foreign_key("from_wh_id", "warehouses", "id");
            t.foreign_key("to_wh_id", "warehouses", "id");
            t.check(
                "chk_transfers_status",
                "status IN ('draft','in_transit','received','cancelled')",
            );
            t.check("chk_transfers_ends", "from_wh_id <> to_wh_id");
        });
        s.create_table("transfer_lines", |t| {
            t.id();
            t.big_integer("transfer_id");
            t.big_integer("product_id");
            t.integer("qty");
            t.unique(&["transfer_id", "product_id"][..])
                .name("ux_transfer_lines");
            t.foreign_key("transfer_id", "transfers", "id");
            t.foreign_key("product_id", "products", "id");
            t.check("chk_transfer_lines_qty", "qty > 0");
        });
        s.create_table("stock_moves", |t| {
            t.id();
            t.big_integer("warehouse_id");
            t.big_integer("product_id");
            t.string("kind").limit(12);
            t.integer("qty");
            t.string("reason").limit(64).null();
            t.timestamp("moved_at");
            t.big_integer("transfer_id").null();
            t.foreign_key("warehouse_id", "warehouses", "id");
            t.foreign_key("product_id", "products", "id");
            t.foreign_key("transfer_id", "transfers", "id");
            t.check(
                "chk_moves_kind",
                "kind IN ('receipt','issue','transfer_out','transfer_in','adjust')",
            );
            t.check("chk_moves_qty", "qty <> 0");
        });
        s.create_table("reservations", |t| {
            t.id();
            t.string("order_ref").limit(16);
            t.big_integer("product_id");
            t.big_integer("warehouse_id");
            t.integer("qty");
            t.string("status").limit(10).default("active");
            t.timestamp("created_at");
            t.timestamp("expires_at");
            t.unique("order_ref");
            t.foreign_key("product_id", "products", "id");
            t.foreign_key("warehouse_id", "warehouses", "id");
            t.check(
                "chk_res_status",
                "status IN ('active','fulfilled','released')",
            );
            t.check("chk_res_qty", "qty > 0");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000002, "create_warehouse", CreateWarehouse),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(stock_levels: StockLevel)]
pub struct Warehouse {
    pub id: Id<Warehouse>,
    pub code: String,
    pub name: String,
    pub region: String,
}

#[model]
#[has_many(stock_levels: StockLevel)]
pub struct Product {
    pub id: Id<Product>,
    pub sku: String,
    pub name: String,
    pub unit_cost: Decimal,
    pub reorder_point: i32,
    pub perishable: bool,
    #[lock_version]
    pub lock_version: i32,
}

#[model(primary_key = (warehouse_id, product_id))]
#[belongs_to(warehouse: Warehouse)]
#[belongs_to(product: Product)]
pub struct StockLevel {
    pub warehouse_id: Id<Warehouse>,
    pub product_id: Id<Product>,
    pub on_hand: i32,
    pub reserved: i32,
    #[lock_version]
    pub lock_version: i32,
}

#[model]
#[has_many(lines: TransferLine)]
pub struct Transfer {
    pub id: Id<Transfer>,
    pub from_wh_id: Id<Warehouse>,
    pub to_wh_id: Id<Warehouse>,
    pub status: String,
    pub created_at: Timestamp,
    pub received_at: Option<Timestamp>,
}

#[model]
#[belongs_to(transfer: Transfer)]
#[belongs_to(product: Product)]
pub struct TransferLine {
    pub id: Id<TransferLine>,
    pub transfer_id: Id<Transfer>,
    pub product_id: Id<Product>,
    pub qty: i32,
}

#[model]
#[belongs_to(warehouse: Warehouse)]
#[belongs_to(product: Product)]
pub struct StockMove {
    pub id: Id<StockMove>,
    pub warehouse_id: Id<Warehouse>,
    pub product_id: Id<Product>,
    pub kind: String,
    pub qty: i32,
    pub reason: Option<String>,
    pub moved_at: Timestamp,
    pub transfer_id: Option<Id<Transfer>>,
}

#[model]
#[belongs_to(product: Product)]
#[belongs_to(warehouse: Warehouse)]
pub struct Reservation {
    pub id: Id<Reservation>,
    pub order_ref: String,
    pub product_id: Id<Product>,
    pub warehouse_id: Id<Warehouse>,
    pub qty: i32,
    pub status: String,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}
