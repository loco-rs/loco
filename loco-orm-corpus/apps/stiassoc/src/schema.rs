//! Migrations and models for the `stiassoc` corpus app: single-table inheritance (`animals`,
//! discriminator `kind`) with associations on the base and on the subclasses, a polymorphic
//! reference to the STI base (`toys.owner_*`) and a has_many through a subclass.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateStiassoc;

impl Change for CreateStiassoc {
    fn change(&self, s: &mut Schema) {
        s.create_table("keepers", |t| {
            t.id();
            t.string("name").limit(32);
        });
        s.create_table("animals", |t| {
            t.id();
            t.string("kind").limit(16).null();
            t.string("name").limit(32);
            t.big_integer("keeper_id").null();
            t.foreign_key("keeper_id", "keepers", "id");
        });
        s.create_table("toys", |t| {
            t.id();
            t.string("name").limit(32);
            t.string("owner_type").limit(32);
            t.big_integer("owner_id");
        });
        s.create_table("bones", |t| {
            t.id();
            t.big_integer("dog_id");
            t.string("label").limit(32);
            t.foreign_key("dog_id", "animals", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_stiassoc", CreateStiassoc),
    )
    .up()
    .await
    .expect("migrate");
}

#[db_enum]
pub enum Kind {
    #[stored("Dog")]
    Dog,
    #[stored("Puppy")]
    Puppy,
    #[stored("Cat")]
    Cat,
}

#[model]
#[has_many(animals: Animal, foreign_key = keeper_id)]
#[has_many(dogs: Dog, foreign_key = keeper_id)]
#[has_many(cats: Cat, foreign_key = keeper_id)]
#[has_many(bones: Bone, through = dogs, source = bones)]
pub struct Keeper {
    pub id: Id<Keeper>,
    pub name: String,
}

#[model(table_name = "animals", sti(column = kind))]
#[belongs_to(keeper: Keeper)]
#[has_many(toys: Toy, as = owner)]
pub struct Animal {
    pub id: Id<Animal>,
    pub kind: Option<Kind>,
    pub name: String,
    pub keeper_id: Option<Id<Keeper>>,
}

#[model(table_name = "animals", sti(column = kind, kinds = [Kind::Dog, Kind::Puppy], within = [Animal]))]
#[belongs_to(keeper: Keeper)]
#[has_many(bones: Bone, foreign_key = dog_id)]
#[has_many(toys: Toy, as = owner)]
pub struct Dog {
    pub id: Id<Dog>,
    pub kind: Kind,
    pub name: String,
    pub keeper_id: Option<Id<Keeper>>,
}

#[model(table_name = "animals", sti(column = kind, kinds = [Kind::Cat], within = [Animal]))]
#[belongs_to(keeper: Keeper)]
pub struct Cat {
    pub id: Id<Cat>,
    pub kind: Kind,
    pub name: String,
    pub keeper_id: Option<Id<Keeper>>,
}

#[model]
#[belongs_to(dog: Dog)]
pub struct Bone {
    pub id: Id<Bone>,
    pub dog_id: Id<Dog>,
    pub label: String,
}

#[model]
pub struct Toy {
    pub id: Id<Toy>,
    pub name: String,
    #[polymorphic(Animal)]
    pub owner: Owner,
}
