use loco_orm::prelude::*;

// `default_load` takes a list of relation names, never a closure or a string.
#[model(table = "things", default_load = "comments")]
pub struct Thing {
    pub id: Id<Thing>,
}

fn main() {}
