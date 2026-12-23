// `#[validate(numericality)]` is for numbers and texts: a `bool` is neither.
use loco_orm::prelude::*;

#[model(table_name = "ab_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[validate(numericality)]
    pub done: Option<bool>,
}

fn main() {}
