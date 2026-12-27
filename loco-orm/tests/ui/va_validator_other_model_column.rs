// A validator files errors on its own model's columns only.
use loco_orm::prelude::*;
use loco_orm::validate::Validator;

#[model(table_name = "va_notes", validate = check)]
pub struct Note {
    pub id: Id<Note>,
    pub body: String,
}

#[model(table_name = "va_tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: String,
}

fn check(v: &Validator<Note>) {
    v.error(Tag::name, "wrong model");
}

fn main() {}
