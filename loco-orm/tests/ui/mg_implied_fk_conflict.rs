use loco_orm::prelude::*;

#[model]
pub struct Parent {
    pub id: Id<Self>,
}

// D1971: an explicitly listed field wins over the implied `parent_id: Id<Parent>`, so a
// conflicting type is the author's own and the foreign key is refused as a key of `Parent`.
#[model]
#[belongs_to(parent: Parent)]
pub struct Child {
    pub id: Id<Self>,
    pub parent_id: String,
}

fn main() {}
