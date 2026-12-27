// strict_loading_test.rb:703 `treasure.looter` on a `strict_loading!` record raises `StrictLoadingViolationError`. A polymorphic relation is read only from a record loaded with it: `looter` on a record whose
// query did not ask for it with `.includes(..)` does not compile ("relation ... is not loaded"), and the lazy `related(..)`
// takes no polymorphic reference.

use loco_orm::prelude::*;

#[model(table_name = "pirates")]
pub struct Pirate {
    pub id: Id<Pirate>,
}

#[model(table_name = "chests")]
pub struct Chest {
    pub id: Id<Chest>,
}

#[model(table_name = "treasures")]
#[belongs_to(chest: Chest)]
pub struct Treasure {
    pub id: Id<Treasure>,
    pub chest_id: Id<Chest>,
    #[polymorphic(Pirate)]
    pub looter: Looter,
}

async fn lazy(db: &Db) -> Result<()> {
    let treasure = Treasure::query().includes(Treasure::chest).first().on(db).await?.unwrap();
    let _ = treasure.looter();
    let _ = treasure.related(Treasure::looter).first().on(db).await?;
    Ok(())
}

fn main() {}
