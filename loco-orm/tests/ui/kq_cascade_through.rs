use loco_orm::prelude::*;

// `cascade` rewrites the child rows of a direct `has_many`: a `through` relation has none.
#[model(table_name = "ui_owners")]
#[has_many(kids: Kid)]
#[has_many(grandkids: Grand, through = kids, source = grandkids)]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model(table_name = "ui_kids")]
#[has_many(grandkids: Grand)]
pub struct Kid {
    pub id: Id<Kid>,
    pub owner_id: Id<Owner>,
}

#[model(table_name = "ui_grands")]
pub struct Grand {
    pub id: Id<Grand>,
    pub kid_id: Id<Kid>,
}

fn probe(owner: Owner) {
    let _ = owner.change().cascade(Owner::grandkids);
}

fn main() {}
