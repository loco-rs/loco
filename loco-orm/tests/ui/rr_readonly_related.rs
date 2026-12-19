// `record.related(rel)` of a `readonly` relation yields `Readonly` rows: no `change`.
use loco_orm::prelude::*;

#[model(table_name = "rr_toys")]
pub struct Toy {
    pub id: Id<Toy>,
    pub pet_id: Id<Pet>,
    pub name: String,
}

#[model(table_name = "rr_pets")]
#[has_many(frozen_toys: Toy, foreign_key = pet_id, readonly)]
pub struct Pet {
    pub id: Id<Pet>,
    pub name: String,
}

async fn write(db: &Db, pet: Pet) -> Result<()> {
    let toy = pet.related(Pet::frozen_toys).first().on(db).await?.unwrap();
    toy.change().set(Toy::name, "x").update(db).await?;
    Ok(())
}

fn main() {}
// probe-expects: E0599
