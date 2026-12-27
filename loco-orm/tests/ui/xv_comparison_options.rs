// `comparison` needs a bound.
use loco_orm::prelude::*;

#[model(table_name = "xv_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[validate(comparison)]
    pub size: i32,
}

fn main() {}
