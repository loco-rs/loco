use loco_orm::prelude::*;

#[model(hooks)]
pub struct Note {
    pub id: Id<Note>,
    pub title: String,
}

fn main() {}
