//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateNested;

impl Change for CreateNested {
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
        s.create_table("parts", |t| {
            t.id();
            t.string("name").limit(30).null();
            t.big_integer("bird_id").null();
            t.index("bird_id");
        });
        for table in ["charms", "amulets"] {
            s.create_table(table, |t| {
                t.id();
                t.string("name").limit(30).null();
                t.big_integer("captain_id").null();
                t.index("captain_id");
            });
        }
        s.create_table("toys", |t| {
            t.id();
            t.string("name").limit(30).null();
            t.big_integer("captain_id").null();
            t.index("captain_id");
        });
        s.create_table("ships", |t| {
            t.id();
            t.string("name").limit(30).null();
            t.big_integer("captain_id").null();
            t.index("captain_id");
        });
        s.create_table("yards", |t| {
            t.id();
            t.string("name").limit(30);
        });
        for table in ["sheds", "bins", "tags", "locks", "docks", "pegs"] {
            s.create_table(table, |t| {
                t.id();
                t.string("name").limit(30);
                t.big_integer("yard_id").null();
                t.index("yard_id");
            });
        }
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_nested", CreateNested),
    )
    .up()
    .await
    .expect("migrate");
}

/// `limit: :charm_limit` on the owner: a "Tight" captain takes one charm, any other three.
pub fn charm_limit(owner: &Captain) -> usize {
    if owner
        .name
        .as_deref()
        .is_some_and(|n| n.starts_with("Tight"))
    {
        1
    } else {
        3
    }
}

/// `reject_if: :reject_charm` on the owner: a charm named like the captain is not saved.
pub fn reject_charm(owner: Option<&Captain>, charm: &CharmParams) -> bool {
    owner.is_some_and(|owner| charm.name.clone().flatten() == owner.name)
}

/// `limit: -> { 2 }`.
pub fn amulet_limit() -> usize {
    2
}

/// `has_many :toys, ..` rejects a toy named "skip".
pub fn skip_toy(p: &ToyParams) -> bool {
    p.name.clone().flatten().as_deref() == Some("skip")
}

#[model(table_name = "captains", params)]
#[has_many(birds: Bird, foreign_key = captain_id,
           nested(allow_destroy, limit = 3, reject_all_blank, index_errors))]
#[has_many(toys: Toy, foreign_key = captain_id, nested(reject_if = skip_toy))]
#[has_one(ship: Ship, foreign_key = captain_id, nested(update_only))]
#[has_many(charms: Charm, foreign_key = captain_id, nested(limit_of = charm_limit, reject_if_of = reject_charm))]
#[has_many(amulets: Amulet, foreign_key = captain_id, nested(limit_fn = amulet_limit))]
pub struct Captain {
    pub id: Id<Captain>,
    pub name: Option<String>,
}

#[model(table_name = "birds", params)]
#[has_many(parts: Part, foreign_key = bird_id, nested(allow_destroy, index_errors))]
pub struct Bird {
    pub id: Id<Bird>,
    #[validate(presence)]
    pub name: Option<String>,
    pub color: String,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "parts", params)]
pub struct Part {
    pub id: Id<Part>,
    #[validate(presence)]
    pub name: Option<String>,
    pub bird_id: Option<Id<Bird>>,
}

#[model(table_name = "toys", params)]
pub struct Toy {
    pub id: Id<Toy>,
    #[validate(presence)]
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "ships", params)]
#[belongs_to(captain: Captain, foreign_key = captain_id, nested)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "yards")]
#[has_many(sheds: Shed, foreign_key = yard_id, dependent = delete)]
#[has_many(bins: Bin, foreign_key = yard_id, dependent = delete_all)]
#[has_many(tags: Tag, foreign_key = yard_id, dependent = nullify)]
#[has_many(locks: Lock, foreign_key = yard_id, dependent = restrict_with_error)]
#[has_many(docks: Dock, foreign_key = yard_id, dependent = restrict_with_exception)]
#[has_many(pegs: Peg, foreign_key = yard_id, dependent = destroy_async)]
pub struct Yard {
    pub id: Id<Yard>,
    pub name: String,
}

macro_rules! child {
    ($($m:ident => $t:literal),+) => {$(
        #[model(table_name = $t)]
        pub struct $m {
            pub id: Id<$m>,
            pub name: String,
            pub yard_id: Option<Id<Yard>>,
        }
    )+};
}
child!(Shed => "sheds", Bin => "bins", Tag => "tags", Lock => "locks", Dock => "docks", Peg => "pegs");

#[model(table_name = "charms", params)]
pub struct Charm {
    pub id: Id<Charm>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}

#[model(table_name = "amulets", params)]
pub struct Amulet {
    pub id: Id<Amulet>,
    pub name: Option<String>,
    pub captain_id: Option<Id<Captain>>,
}
