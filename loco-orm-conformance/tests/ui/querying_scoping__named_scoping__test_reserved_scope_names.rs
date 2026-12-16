// named_scoping_test.rb:337 `scope :create, -> { .. }` (and `relation`, ..) raises `ArgumentError` ("You tried to define a scope named
// \"create\" on the model .., but Active Record already defined a class method with the same name"). A scope is an inherent function of the
// model: one named like a function the model already has (`new`) is a duplicate definition (D3116).
use loco_orm::prelude::*;

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
}

impl Topic {
    pub fn new() -> Query<Topic> {
        Topic::query()
    }
}

fn main() {}
