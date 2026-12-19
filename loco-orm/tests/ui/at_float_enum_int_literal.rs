use loco_orm::prelude::*;

#[db_enum(float)]
pub enum Rating {
    #[stored(1)]
    High,
}

fn main() {}
