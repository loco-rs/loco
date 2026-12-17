//! Attrtypes2 (D2803): the built-in attribute types Rails names (`:decimal`, `:boolean`, `:date`, `:json`) over columns.

use loco_orm::cast::{BooleanAttr, DateAttr, DecimalAttr, JsonAttr};
use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::types::Attr;

pub struct CreateThings;

impl Change for CreateThings {
    fn change(&self, s: &mut Schema) {
        s.create_table("things", |t| {
            t.id();
            t.decimal("price", 5, 2).null();
            t.boolean("flag").null();
            t.date("born").null();
            t.text("cfg").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000090, "create_things", CreateThings),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Thing {
    pub id: Id<Thing>,
    pub price: Option<Attr<DecimalAttr<5, 2>>>,
    pub flag: Option<Attr<BooleanAttr>>,
    pub born: Option<Attr<DateAttr>>,
    pub cfg: Option<Attr<JsonAttr>>,
}

fn price_default() -> Attr<DecimalAttr<5, 2>> {
    Attr::<DecimalAttr<5, 2>>::cast("1.239").unwrap().unwrap()
}
fn flag_default() -> Attr<BooleanAttr> {
    Attr::<BooleanAttr>::cast("f").unwrap().unwrap()
}
fn born_default() -> Attr<DateAttr> {
    Attr::<DateAttr>::cast("2026-05-06").unwrap().unwrap()
}
fn cfg_default() -> Attr<JsonAttr> {
    Attr::<JsonAttr>::cast(serde_json::json!({"n": 1}))
        .unwrap()
        .unwrap()
}

/// `Class.new(ActiveRecord::Base) { attribute :price, :decimal, precision: 5, scale: 2, default: "1.239" .. }`
#[model(table_name = "things")]
pub struct Fresh {
    pub id: Id<Fresh>,
    #[column(initial = price_default)]
    pub price: Option<Attr<DecimalAttr<5, 2>>>,
    #[column(initial = flag_default)]
    pub flag: Option<Attr<BooleanAttr>>,
    #[column(initial = born_default)]
    pub born: Option<Attr<DateAttr>>,
    #[column(initial = cfg_default)]
    pub cfg: Option<Attr<JsonAttr>>,
}
