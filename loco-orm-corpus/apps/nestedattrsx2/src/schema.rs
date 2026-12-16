//! Migrations and models.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAll;

impl Change for CreateAll {
    fn change(&self, s: &mut Schema) {
        s.create_table("captains", |t| {
            t.id();
            t.string("name").limit(30).null();
        });
        s.create_table("birds", |t| {
            t.id();
            t.string("name").limit(30).null();
            t.string("color").limit(20);
            t.big_integer("captain_id").null();
            t.index("captain_id");
        });
        s.create_table("toys", |t| {
            t.id();
            t.string("name").limit(30).null();
            t.big_integer("captain_id").null();
            t.index("captain_id");
        });
        s.add_index("toys", "name").unique();
        for table in ["boats", "ships"] {
            s.create_table(table, |t| {
                t.id();
                t.string("name").limit(30).null();
                t.big_integer("captain_id").null();
                t.index("captain_id");
            });
        }
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_all", CreateAll),
    )
    .up()
    .await
    .expect("migrate");
}

/// `reject_if: ->(a) { a["name"] == "skip" }`.
pub fn skip_toy(p: &ToyParams) -> bool {
    p.name.clone().flatten().as_deref() == Some("skip")
}

#[model(table_name = "captains", params)]
#[has_many(birds: Bird, foreign_key = captain_id,
           nested(allow_destroy, limit = 3, reject_all_blank, index_errors))]
#[has_many(toys: Toy, foreign_key = captain_id, nested(allow_destroy, reject_if = skip_toy))]
#[has_one(boat: Boat, foreign_key = captain_id, nested(allow_destroy))]
#[has_one(ship: Ship, foreign_key = captain_id, nested(update_only, allow_destroy))]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: Option<String>,
}

#[model(table_name = "birds", params)]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: String,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "toys", params)]
pub struct Toy {
    pub id: Id<Toy>,
    #[validate(presence)]
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "boats", params)]
pub struct Boat {
    pub id: Id<Boat>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "ships", params)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}
