// strict_loading_test.rb:74 in `n_plus_one_only` mode `developer.ship.parts.first.trinkets.to_a` raises `StrictLoadingViolationError`: the ship's parts
// load, but each part is strict about its own relations. A ship read from `dev.ship()` has `parts()` only when the query asked for it with
// `.includes((Developer::ship, Ship::parts))`, and a part has `trinkets()` only likewise: the lazy chain the Rails test provokes does not compile.

use loco_orm::prelude::*;

#[model(table_name = "developers")]
#[has_one(ship: Ship)]
pub struct Developer {
    pub id: Id<Developer>,
}

#[model(table_name = "ships")]
#[belongs_to(developer: Developer)]
#[has_many(parts: ShipPart)]
pub struct Ship {
    pub id: Id<Ship>,
    pub developer_id: Option<Id<Developer>>,
}

#[model(table_name = "ship_parts")]
#[belongs_to(ship: Ship)]
#[has_many(trinkets: Trinket)]
pub struct ShipPart {
    pub id: Id<ShipPart>,
    pub ship_id: Option<Id<Ship>>,
}

#[model(table_name = "trinkets")]
#[belongs_to(part: ShipPart)]
pub struct Trinket {
    pub id: Id<Trinket>,
    pub part_id: Option<Id<ShipPart>>,
}

async fn lazy(db: &Db) -> Result<()> {
    let dev = Developer::query().includes(Developer::ship).first().on(db).await?.unwrap();
    let _ = dev.ship().unwrap().parts();
    Ok(())
}

fn main() {}

// probe-expects: E0599
