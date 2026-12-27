// nested_attributes_test.rb:66: `Pirate.accepts_nested_attributes_for :honesty` names an association that does not exist and raises at run time. A relation is a typed constant of the model; `Pirate::honesty` does not exist, so the call does not compile.

use loco_orm_conformance::ar::assoc::n2::*;
use loco_orm_conformance::prelude::*;

async fn update(pirate: Pirate, db: &Db) -> Result<()> {
    Graph::of(&pirate)
        .nested(Pirate::honesty, ShipParams::default())
        .save(db)
        .await?;
    Ok(())
}

fn main() {}
// probe-expects: E0599
