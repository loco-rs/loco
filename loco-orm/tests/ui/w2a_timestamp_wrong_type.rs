use loco_orm::prelude::*;

#[model]
pub struct Doc {
    pub id: Id<Doc>,
    #[timestamp(updated)]
    pub changed_on: String,
}

fn main() {}
