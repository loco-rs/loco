// A number and a text have no order (Ruby: "comparison of Integer with String failed").
use loco_orm::prelude::*;

#[model(table_name = "xv_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[validate(comparison(less_than = "cat"))]
    pub size: i32,
}

fn main() {}
