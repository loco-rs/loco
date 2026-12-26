use loco_orm::prelude::*;

#[db_enum(float)]
pub enum Rating {
    #[stored(0.5)]
    Medium,
    High,
}

fn main() {}
