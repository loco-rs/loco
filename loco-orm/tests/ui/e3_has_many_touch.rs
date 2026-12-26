use loco_orm::prelude::*;

#[model(table_name = "owners")]
#[has_many(parts: Part, foreign_key = owner_id, touch)]
pub struct Owner {
    pub id: Id<Owner>,
}

#[model(table_name = "parts")]
pub struct Part {
    pub id: Id<Part>,
    pub owner_id: Option<i64>,
}

fn main() {}
