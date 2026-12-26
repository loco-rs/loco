// nested_attributes_test.rb:258 `Treasure.new(name: "pearl", looter_attributes: { catchphrase: "Arrr" })` raises `ArgumentError` ("Cannot build association `looter'. Are you trying to build a polymorphic one-to-one association?"). The attributes do not say which model to build. `Graph::nested_morph::<_, Pirate>(..)` names the model; `nested` without one does not type-check.

use loco_orm_conformance::ar::assoc::n2::PirateParams;
use loco_orm_conformance::ar::assoc::xo::Treasure;
use loco_orm_conformance::prelude::*;

async fn build(db: &Db) -> Result<()> {
    Graph::create(Treasure::new().set(Treasure::name, "pearl"))
        .nested(Treasure::looter, PirateParams::default())
        .save()
        .on(db)
        .await?;
    Ok(())
}

fn main() {}
