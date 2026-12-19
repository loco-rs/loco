use loco_orm::prelude::*;

// `update_only` is for a single record: a collection has none to update.
#[model(table_name = "crews")]
#[has_and_belongs_to_many(members: Member, join_table = "crews_members", nested(update_only))]
pub struct Crew {
    pub id: Id<Crew>,
}

#[model(table_name = "members", params)]
pub struct Member {
    pub id: Id<Member>,
}

fn main() {}
