// nested_attributes_test.rb:634 `@ship.update(pirate_attributes: "foo")` raises `ArgumentError` ("Hash expected for `pirate` attributes, got String"). The nested attributes are a typed
// params value (`PirateParams`), so a string does not type-check.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

async fn update(ship: Ship, db: &Db) -> Result<()> {
    Graph::of(&ship).nested(Ship::pirate, "foo").save().on(db).await?;
    Ok(())
}

fn main() {}
