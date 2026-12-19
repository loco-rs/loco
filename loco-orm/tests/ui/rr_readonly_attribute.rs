// Rails' `ReadonlyAttributeError` on `update(name: ..)` of an `attr_readonly` column: no setter exists.
use loco_orm::prelude::*;

#[model(table_name = "rr_ships")]
pub struct Ship {
    pub id: Id<Ship>,
    #[column(readonly)]
    pub name: String,
}

async fn write(db: &Db, ship: Ship) -> Result<()> {
    ship.change().set(Ship::name, "changed name").update().on(db).await?;
    Ok(())
}

fn main() {}
