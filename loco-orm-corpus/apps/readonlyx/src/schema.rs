//! Readonlyx (XF, D2502): owners and their gadgets; `ship` is `attr_readonly`.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateReadonlyx;

impl Change for CreateReadonlyx {
    fn change(&self, s: &mut Schema) {
        s.create_table("owners", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("gadgets", |t| {
            t.id();
            t.big_integer("owner_id");
            t.string("name").limit(20);
            t.string("ship").limit(20).null();
            t.integer("qty");
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000017, "create_readonlyx", CreateReadonlyx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(gadgets: Gadget)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model]
#[belongs_to(owner: Owner)]
pub struct Gadget {
    pub id: Id<Gadget>,
    pub owner_id: Id<Owner>,
    pub name: String,
    #[column(readonly)]
    pub ship: Option<String>,
    pub qty: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
