use loco_orm::prelude::*;

#[model]
pub struct Doc {
    pub id: Id<Doc>,
    #[lock_version]
    pub lock_version: String,
}

fn main() {}
