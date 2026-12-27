// `range(.., digits = n)` rounds decimals to significant digits; a text column has none.
use loco_orm::prelude::*;

#[model(table_name = "vi_notes")]
pub struct Note {
    pub id: Id<Note>,
    #[validate(range(min = "a".to_owned(), digits = 15))]
    pub body: Option<String>,
}

fn main() {}
