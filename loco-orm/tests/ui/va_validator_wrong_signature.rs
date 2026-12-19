// `#[model(validate = f)]` takes a `fn(&Validator<Self>)`, not a function over another type.
use loco_orm::prelude::*;

#[model(table_name = "va_notes", validate = check)]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

fn check(_: &String) {}

fn main() {}
