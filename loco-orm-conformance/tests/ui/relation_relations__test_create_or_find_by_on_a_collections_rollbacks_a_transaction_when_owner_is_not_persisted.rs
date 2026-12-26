// relations_test.rb:1633 `car.wheels.create_or_find_by!(size: 1500)` on an owner that was not saved raises `RecordNotSaved`. A collection writer is
// reached from a stored record: a `NewCar` builder has no `related`.

use loco_orm::NewRow;
use loco_orm::prelude::*;

#[model(table_name = "cars")]
#[has_many(wheels: Wheel)]
pub struct Car {
    pub id: Id<Car>,
    pub name: Option<String>,
}

#[model(table_name = "wheels")]
#[belongs_to(car: Car)]
pub struct Wheel {
    pub id: Id<Wheel>,
    pub size: Option<i32>,
    pub car_id: Option<Id<Car>>,
}

async fn wheels(db: &Db) -> Result<(Wheel, bool)> {
    let car = Car::new().set(Car::name, "Civic");
    car.related(Car::wheels).create_or_find_by(Wheel::size.eq(1500), Wheel::new().set(Wheel::size, 1500)).on(db).await
}

async fn unsaved_wheels(db: &Db) -> Result<(Wheel, bool)> {
    let car = Car::new().set(Car::name, "Civic").unsaved(db).await?;
    car.related(Car::wheels).create_or_find_by(Wheel::size.eq(1500), Wheel::new().set(Wheel::size, 1500)).on(db).await
}

// The same call on a stored record compiles.
async fn stored(car: Car, db: &Db) -> Result<(Wheel, bool)> {
    car.related(Car::wheels).create_or_find_by(Wheel::size.eq(1500), Wheel::new().set(Wheel::size, 1500)).on(db).await
}

fn main() {}
// probe-expects: E0599
