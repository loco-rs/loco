// inverse_associations_test.rb:163 `test_has_one_and_belongs_to_automatic_inverse_shares_objects`: Rails shares ONE object between parent and child, so changing it through
// a parent's child (`car.bulb`) is seen on the other side. A loaded row is a value and its association accessor hands out `&`:
// there is no instance to share and assigning through the reference does not compile (D110, D2807).

use loco_orm::prelude::*;
use loco_orm_conformance::ar::assoc::i1::*;

async fn shared(db: &Db) -> Result<()> {
    let parent = Car::query().includes(Car::bulb).first().on(db).await?.unwrap();
    parent.bulb().unwrap().name = None;
    Ok(())
}

fn main() {}
