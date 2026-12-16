//! Stinames (D2002): STI with a custom inheritance column (`kind`), an overridden `sti_name`
//! (`SportsCar` is stored as "Sports"), a legacy stored name read as a class (`find_sti_class`), full and
//! demodulized stored class names (`store_full_sti_class`), `becomes` / `becomes!`, and associations to subtypes.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateStinames;

impl Change for CreateStinames {
    fn change(&self, s: &mut Schema) {
        s.create_table("owners", |t| {
            t.id();
            t.string("name").limit(10);
        });
        s.create_table("vehicles", |t| {
            t.id();
            t.string("kind").limit(20).null();
            t.string("name").limit(10);
            t.integer("wheels");
            t.big_integer("owner_id").null();
            t.foreign_key("owner_id", "owners", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_stinames", CreateStinames),
    )
    .up()
    .await
    .expect("migrate");
}

/// The stored class names. `SportsCar#sti_name` is "Sports"; "Legacy" is read as a `Car`
/// (`find_sti_class`) and never written; `Boat` stores its demodulized name.
#[db_enum]
pub enum Kind {
    #[stored("Fleet::Car")]
    #[also("Legacy")]
    Car,
    #[stored("Fleet::Truck")]
    Truck,
    #[stored("Sports")]
    SportsCar,
    #[stored("Boat")]
    Boat,
}

#[model]
#[has_many(vehicles: Vehicle)]
#[has_many(cars: Car, foreign_key = owner_id)]
pub struct Owner {
    pub id: Id<Owner>,
    pub name: String,
}

#[model(table_name = "vehicles", sti(column = kind))]
#[belongs_to(owner: Owner)]
pub struct Vehicle {
    pub id: Id<Vehicle>,
    pub kind: Option<Kind>,
    pub name: String,
    pub wheels: i32,
    pub owner_id: Option<Id<Owner>>,
}

#[model(table_name = "vehicles", sti(column = kind, kinds = [Kind::Car, Kind::SportsCar]))]
#[belongs_to(owner: Owner)]
pub struct Car {
    pub id: Id<Car>,
    pub kind: Kind,
    pub name: String,
    pub wheels: i32,
    pub owner_id: Option<Id<Owner>>,
}

#[model(table_name = "vehicles", sti(column = kind, kinds = [Kind::Truck]))]
pub struct Truck {
    pub id: Id<Truck>,
    pub kind: Kind,
    pub name: String,
    pub wheels: i32,
    pub owner_id: Option<Id<Owner>>,
}

#[model(table_name = "vehicles", sti(column = kind, kinds = [Kind::SportsCar]))]
pub struct SportsCar {
    pub id: Id<SportsCar>,
    pub kind: Kind,
    pub name: String,
    pub wheels: i32,
    pub owner_id: Option<Id<Owner>>,
}

#[model(table_name = "vehicles", sti(column = kind, kinds = [Kind::Boat]))]
pub struct Boat {
    pub id: Id<Boat>,
    pub kind: Kind,
    pub name: String,
    pub wheels: i32,
    pub owner_id: Option<Id<Owner>>,
}

#[sti_enum(base = Vehicle, kind = Kind, column = kind)]
pub enum AnyVehicle {
    #[base]
    Vehicle(Vehicle),
    Car(Car),
    Truck(Truck),
    SportsCar(SportsCar),
    Boat(Boat),
}
