//! Warehouse migrations (Loco owns the schema, CONVENTIONS section 7) and the models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateWarehouse;

impl Change for CreateWarehouse {
    fn change(&self, s: &mut Schema) {
        s.create_table("warehouses", |t| {
            t.id();
            t.string("code").limit(16);
            t.string("name").limit(100);
            t.timestamps();
            t.unique("code");
        });
        s.create_table("items", |t| {
            t.id();
            t.string("sku").limit(32);
            t.string("name").limit(100);
            t.decimal("unit_cost", 10, 2);
            t.boolean("active").default(true);
            t.timestamps();
            t.unique("sku");
            t.check_constraint("chk_items_cost", "unit_cost >= 0");
        });
        s.create_table("stock_levels", |t| {
            t.id();
            t.bigint("warehouse_id");
            t.bigint("item_id");
            t.integer("on_hand").default(0);
            t.integer("reserved").default(0);
            t.integer("lock_version").default(0);
            t.timestamps();
            t.unique(&["warehouse_id", "item_id"][..])
                .name("ux_stock_levels");
            t.foreign_key("warehouses")
                .column("warehouse_id")
                .on_delete(OnDelete::Cascade);
            t.foreign_key("items").column("item_id");
            t.check_constraint("chk_levels_on_hand", "on_hand >= 0");
            t.check_constraint(
                "chk_levels_reserved",
                "reserved >= 0 AND reserved <= on_hand",
            );
        });
        s.create_table("stock_moves", |t| {
            t.id();
            t.bigint("warehouse_id");
            t.bigint("item_id");
            t.integer("delta");
            t.string("kind").limit(16);
            t.string("reference").limit(64).null();
            t.timestamp("created_at");
            t.foreign_key("warehouses").column("warehouse_id");
            t.foreign_key("items").column("item_id");
            t.check_constraint(
                "chk_moves_kind",
                "kind IN ('receipt','issue','transfer_in','transfer_out','adjust')",
            );
            t.check_constraint("chk_moves_delta", "delta <> 0");
        });
        s.create_table("reservations", |t| {
            t.id();
            t.bigint("warehouse_id");
            t.bigint("item_id");
            t.integer("qty");
            t.string("status").limit(12).default("active");
            t.string("order_ref").limit(64).null();
            t.timestamps();
            t.foreign_key("warehouses").column("warehouse_id");
            t.foreign_key("items").column("item_id");
            t.check_constraint("chk_res_qty", "qty > 0");
            t.check_constraint(
                "chk_res_status",
                "status IN ('active','released','fulfilled')",
            );
        });
        s.create_table("bom_lines", |t| {
            t.id();
            t.bigint("parent_id");
            t.bigint("component_id");
            t.integer("qty_per");
            t.unique(&["parent_id", "component_id"][..])
                .name("ux_bom_lines");
            t.foreign_key("items").column("parent_id");
            t.foreign_key("items").column("component_id");
            t.check_constraint("chk_bom_qty", "qty_per > 0");
            t.check_constraint("chk_bom_self", "parent_id <> component_id");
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
pub struct Warehouse {
    pub id: Id<Warehouse>,
    pub code: String,
    pub name: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    pub sku: String,
    pub name: String,
    #[column(decimal(10, 2))]
    pub unit_cost: Decimal,
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "stock_levels")]
pub struct StockLevel {
    pub id: Id<StockLevel>,
    pub warehouse_id: i64,
    pub item_id: i64,
    pub on_hand: i32,
    pub reserved: i32,
    #[lock_version]
    pub lock_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "stock_moves")]
pub struct StockMove {
    pub id: Id<StockMove>,
    pub warehouse_id: i64,
    pub item_id: i64,
    pub delta: i32,
    pub kind: String,
    pub reference: Option<String>,
    pub created_at: Timestamp,
}

#[model]
pub struct Reservation {
    pub id: Id<Reservation>,
    pub warehouse_id: i64,
    pub item_id: i64,
    pub qty: i32,
    pub status: String,
    pub order_ref: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "bom_lines")]
pub struct BomLine {
    pub id: Id<BomLine>,
    pub parent_id: i64,
    pub component_id: i64,
    pub qty_per: i32,
}
