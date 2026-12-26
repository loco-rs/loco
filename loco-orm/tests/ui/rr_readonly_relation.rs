// A row read through a `readonly` relation is a `Readonly<T>`: it has no `change`.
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

async fn write(db: &Db) -> Result<()> {
    let pet = Pet::query().includes(Pet::frozen_toys).first().on(db).await?.unwrap();
    pet.frozen_toys()[0].change().set(Toy::name, "x").update(db).await?;
    Ok(())
}

fn main() {}
// probe-expects: E0599
