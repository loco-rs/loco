// nested_attributes_test.rb:803 `pirate.birds_attributes = "foo"` raises `ArgumentError` ("Hash or Array expected for `birds` attributes, got String"). The nested attributes of a
// collection are typed (`NestedMany<BirdParams>`), so a string does not type-check.
// `{}` and `Hash.new` raise nothing: an empty collection compiles.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

async fn update(pirate: Pirate, db: &Db) -> Result<()> {
    Graph::of(&pirate).nested(Pirate::birds, Vec::<BirdParams>::new()).save().on(db).await?;
    Graph::of(&pirate).nested(Pirate::birds, "foo").save().on(db).await?;
    Ok(())
}

fn main() {}
