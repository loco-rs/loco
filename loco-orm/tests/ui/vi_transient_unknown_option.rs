// Only `decimal(precision, scale)` follows `#[transient(..)]`.
use loco_orm::prelude::*;

#[model(table_name = "vi_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[transient(float)]
    pub body: f64,
}

fn main() {}
