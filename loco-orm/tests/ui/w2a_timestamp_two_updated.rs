use loco_orm::prelude::*;

#[model]
pub struct Doc {
    pub id: Id<Doc>,
    pub updated_at: Timestamp,
    #[timestamp(updated)]
    pub changed_on: Timestamp,
}

fn main() {}
