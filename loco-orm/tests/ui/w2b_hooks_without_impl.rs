use loco_orm::prelude::*;

#[model(hooks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

// `#[model(hooks)]` promises an `impl Hooks for Note`; there is none.
fn main() {}
