//! STI (XF, D1872): vehicles.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateSti;

impl Change for CreateSti {
    fn change(&self, s: &mut Schema) {
        s.create_table("vehicles", |t| {
            t.id();
            t.string("type").limit(20).null();
            t.string("name").limit(20);
            t.integer("doors").null();
            t.integer("payload").null();
            t.integer("speed").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000011, "create_sti", CreateSti),
    )
    .up()
    .await
    .expect("migrate");
}

/// The stored class names (Rails `sti_name`): Truck is stored as `Lorry`.
#[db_enum]
pub enum Kind {
    #[stored("Car")]
    #[also("Legacy")]
    Car,
    #[stored("SportsCar")]
    SportsCar,
    #[stored("Lorry")]
    Truck,
}

#[model(table_name = "vehicles", sti(column = r#type))]
pub struct Vehicle {
    pub id: Id<Vehicle>,
    pub r#type: Option<Kind>,
    pub name: String,
    pub doors: Option<i32>,
    pub payload: Option<i32>,
    pub speed: Option<i32>,
}

#[model(table_name = "vehicles", sti(column = r#type, kinds = [Kind::Car, Kind::SportsCar]))]
pub struct Car {
    pub id: Id<Car>,
    pub r#type: Kind,
    pub name: String,
    #[validate(presence)]
    pub doors: Option<i32>,
    pub payload: Option<i32>,
    pub speed: Option<i32>,
}

impl Car {
    pub fn fast(q: Query<Self>) -> Query<Self> {
        q.filter(Car::speed.ge(110))
    }
}

#[model(table_name = "vehicles", sti(column = r#type, kinds = [Kind::SportsCar]))]
pub struct SportsCar {
    pub id: Id<SportsCar>,
    pub r#type: Kind,
    pub name: String,
    #[validate(presence)]
    pub doors: Option<i32>,
    pub payload: Option<i32>,
    pub speed: Option<i32>,
}

#[model(table_name = "vehicles", sti(column = r#type, kinds = [Kind::Truck]))]
pub struct Truck {
    pub id: Id<Truck>,
    pub r#type: Kind,
    pub name: String,
    pub doors: Option<i32>,
    #[validate(presence, range(min = 1, allow_nil))]
    pub payload: Option<i32>,
    pub speed: Option<i32>,
}

#[sti_enum(base = Vehicle, kind = Kind, column = r#type)]
pub enum AnyVehicle {
    #[base]
    Vehicle(Vehicle),
    Car(Car),
    SportsCar(SportsCar),
    Truck(Truck),
}
