// nested_attributes_test.rb:258 `Treasure.new(name: "pearl", looter_attributes: { catchphrase: "Arrr" })` raises `ArgumentError` ("Cannot build association `looter'. Are you trying to build a polymorphic one-to-one association?"). A polymorphic `belongs_to` is a `#[polymorphic]` over several models, which has no nested attributes: the call does not type-check.

use loco_orm_conformance::ar::assoc::n2::PirateParams;
use loco_orm_conformance::ar::assoc::xo::Treasure;
use loco_orm_conformance::prelude::*;

async fn build(db: &Db) -> Result<()> {
    Graph::create(Treasure::new().set(Treasure::name, "pearl"))
        .nested(Treasure::looter, PirateParams::default())
        .save(db)
        .await?;
    Ok(())
}

fn main() {}
