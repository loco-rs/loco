// has_many_associations_test.rb:519 `bulbs.to_a; assert_no_queries { bulbs.first }`. The loaded collection is a slice returned by a sync accessor, present only on a row read with `.includes(Car::bulbs)`; a row without it has no `bulbs()`.

use loco_orm::prelude::*;

#[model(table_name = "cars")]
#[has_many(bulbs: Bulb)]
pub struct Car {
    pub id: Id<Car>,
}

#[model(table_name = "bulbs")]
#[belongs_to(car: Car)]
pub struct Bulb {
    pub id: Id<Bulb>,
    pub car_id: Id<Car>,
}

async fn probe(db: &Db) -> Result<()> {
    let car = Car::query().first().on(db).await?.unwrap();
    let _ = car.bulbs().first();
    Ok(())
}

fn main() {}

// probe-expects: E0599 (an accessor exists only on a row read with its relation: the guarantee is the missing method)
