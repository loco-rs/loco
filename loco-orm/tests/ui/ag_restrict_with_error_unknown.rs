// `dependent = restrict_with_error` is accepted; a misspelt word is refused with the list.
use loco_orm::prelude::*;

#[model(table = "owners")]
#[has_many(pets: Pet, dependent = restrict_with_errors)]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model(table = "pets")]
#[belongs_to(owner: Owner)]
pub struct Pet {
    pub id: Id<Pet>,
    pub owner_id: Id<Owner>,
}

fn main() {}
