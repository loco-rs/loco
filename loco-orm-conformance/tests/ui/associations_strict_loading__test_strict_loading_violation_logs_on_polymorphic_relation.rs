// strict_loading_test.rb:723 `test_strict_loading_violation_logs_on_polymorphic_relation`: with the action set to `:log`,
// `treasure.looter` on a `strict_loading!` record runs and logs the violation. A polymorphic relation is read only from a
// record loaded with it: `looter` on a record whose query did not ask for it with `.includes(..)` has no reader, so there is
// no lazy read to run or to log (the sibling row `..._violation_on_polymorphic_relation` is the same probe).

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
    db.set_action_on_strict_loading_violation(loco_orm::StrictLoadingAction::Log);
    let treasure = Treasure::query().includes(Treasure::chest).first().on(db).await?.unwrap();
    let _ = treasure.looter();
    let _ = treasure.related(Treasure::looter).first().on(db).await?;
    Ok(())
}

fn main() {}
