use loco_orm::prelude::*;

#[model]
pub struct Doc {
    pub id: Id<Doc>,
    #[lock_version]
    #[timestamp(updated)]
    pub version: i32,
}

fn main() {}
