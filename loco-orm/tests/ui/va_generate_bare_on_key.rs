// The bare `generate` callback form is for a plain column; a key takes `generate = f`.
use loco_orm::prelude::*;

#[model(table = "va_notes")]
pub struct Note {
    #[key]
    #[column(generate)]
    pub id: Uuid,
    pub body: String,
}

fn main() {}
