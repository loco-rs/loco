// `#[validate(numericality)]` is for number columns: a `String` field would pass any text.
use loco_orm::prelude::*;

#[model(table = "ab_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[validate(numericality)]
    pub body: Option<String>,
}

fn main() {}
