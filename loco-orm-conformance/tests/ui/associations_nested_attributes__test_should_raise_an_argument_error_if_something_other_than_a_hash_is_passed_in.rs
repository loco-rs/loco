// nested_attributes_test.rb:451 `update(ship_attributes: "foo")` raises `ArgumentError` ("Hash expected for `ship` attributes, got String"). The nested attributes are a typed
// params value (`ShipParams`), so a string does not type-check.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

async fn update(pirate: Pirate, db: &Db) -> Result<()> {
    Graph::of(&pirate).nested(Pirate::ship, "foo").save().on(db).await?;
    Ok(())
}

fn main() {}
