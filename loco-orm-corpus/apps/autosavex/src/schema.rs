//! Migrations and models: a captain with a ship and birds, related four ways (autosave, plain, off, unchecked).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;

impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("captains", |t| {
            t.id();
            t.string("name").limit(30).null();
        });
        s.create_table("ships", |t| {
            t.id();
            t.string("name").limit(30).null();
            t.big_integer("captain_id").null();
        });
        s.create_table("birds", |t| {
            t.id();
            t.string("name").limit(30).null();
            t.string("color").limit(30);
            t.big_integer("captain_id").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_tables", CreateTables),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "captains")]
#[has_one(ship: Ship, foreign_key = captain_id, autosave)]
#[has_one(plain_ship: Ship, foreign_key = captain_id)]
#[has_one(manual_ship: Ship, foreign_key = captain_id, autosave = false)]
#[has_many(birds: Bird, foreign_key = captain_id, autosave)]
#[has_many(indexed_birds: Bird, foreign_key = captain_id, autosave)]
#[has_many(plain_birds: Bird, foreign_key = captain_id)]
#[has_many(unchecked_birds: Bird, foreign_key = captain_id, autosave, validate = false)]
pub struct Captain {
    pub id: Id<Captain>,
    #[validate(presence)]
    pub name: Option<String>,
}

#[model(table_name = "ships")]
#[belongs_to(captain: Captain, autosave)]
pub struct Ship {
    pub id: Id<Ship>,
    #[validate(presence)]
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "birds")]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: String,
    pub captain_id: Option<Id<Captain>>,
}
