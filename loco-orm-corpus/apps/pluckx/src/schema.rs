//! Migrations and models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePluckx;

impl Change for CreatePluckx {
    fn change(&self, s: &mut Schema) {
        s.create_table("categories", |t| {
            t.id();
            t.string("name").limit(32);
        });
        s.create_table("items", |t| {
            t.id();
            t.big_integer("category_id");
            t.string("name").limit(32);
            t.string("kind").limit(16);
            t.integer("level");
            t.integer("qty").null();
            t.boolean("active");
            t.double("weight");
            t.decimal("price", 8, 2);
            t.date("made_on");
            t.timestamp("stocked_at").null();
            t.foreign_key("category_id", "categories", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_pluckx", CreatePluckx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(items: Item)]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
}

#[model]
#[belongs_to(category: Category)]
pub struct Item {
    pub id: Id<Item>,
    pub category_id: Id<Category>,
    pub name: String,
    pub kind: String,
    pub level: i32,
    pub qty: Option<i32>,
    pub active: bool,
    pub weight: f64,
    pub price: Decimal,
    pub made_on: Date,
    pub stocked_at: Option<Timestamp>,
}
