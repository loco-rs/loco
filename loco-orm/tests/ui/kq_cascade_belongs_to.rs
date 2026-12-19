use loco_orm::prelude::*;

// `cascade` rewrites the child rows of a `has_one` / `has_many`: a `belongs_to` has none.
#[model(table_name = "ui_owners")]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model(table_name = "ui_kids")]
#[belongs_to(owner: Owner)]
pub struct Kid {
    pub id: Id<Kid>,
    pub owner_id: Id<Owner>,
}

fn probe(kid: Kid) {
    let _ = kid.change().cascade(Kid::owner);
}

fn main() {}
