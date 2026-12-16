//! Stockroom (KPI 17 round, D1116): migrations and models. Locations (a tree), items with an enum
//! kind, a decimal price and a JSON document, and stock moves with a decimal cost and optional JSON.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use serde_json::Value;

pub struct CreateStockroom;

impl Change for CreateStockroom {
    fn change(&self, s: &mut Schema) {
        s.create_table("locations", |t| {
            t.id();
            t.string("name").limit(30);
            t.big_integer("parent_id").null();
            t.foreign_key("parent_id", "locations", "id");
        });
        s.create_table("items", |t| {
            t.id();
            t.string("sku").limit(12);
            t.string("name").limit(40);
            t.enum_text("kind", ["tool", "part", "fluid", "packaging"]);
            t.decimal("price", 10, 2);
            t.integer("qty");
            t.jsonb("attrs");
            t.timestamp("created_at");
            t.timestamp("updated_at");
            t.unique("sku");
        });
        s.create_table("moves", |t| {
            t.id();
            t.big_integer("item_id");
            t.big_integer("location_id");
            t.integer("delta");
            t.decimal("unit_cost", 12, 4);
            t.jsonb("meta").null();
            t.timestamp("moved_at");
            t.index(&["item_id"][..]);
            t.foreign_key("item_id", "items", "id");
            t.foreign_key("location_id", "locations", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000002, "create_stockroom", CreateStockroom),
    )
    .up()
    .await
    .expect("migrate");
}

#[db_enum(text)]
pub enum Kind {
    Tool,
    Part,
    Fluid,
    Packaging,
}

#[model]
#[has_many(children: Location, foreign_key = parent_id)]
#[belongs_to(parent: Location)]
#[has_many(moves: StockMove)]
pub struct Location {
    pub id: Id<Location>,
    pub name: String,
    pub parent_id: Option<Id<Location>>,
}

#[model]
#[has_many(moves: StockMove)]
pub struct Item {
    pub id: Id<Item>,
    pub sku: String,
    pub name: String,
    pub kind: Kind,
    pub price: Decimal,
    pub qty: i32,
    pub attrs: Json<Value>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[model(table_name = "moves")]
#[belongs_to(item: Item)]
#[belongs_to(location: Location)]
pub struct StockMove {
    pub id: Id<StockMove>,
    pub item_id: Id<Item>,
    pub location_id: Id<Location>,
    pub delta: i32,
    pub unit_cost: Decimal,
    pub meta: Option<Json<Value>>,
    pub moved_at: Timestamp,
}
