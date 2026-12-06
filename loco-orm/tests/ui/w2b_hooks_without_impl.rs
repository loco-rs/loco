use loco_orm::prelude::*;

#[model(callbacks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

// `#[model(callbacks)]` promises an `impl Callbacks for Note`; there is none.
fn main() {}
