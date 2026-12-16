use loco_orm::prelude::*;

// `default_load` takes a list of relation names, never a closure or a string.
#[model(table_name = "things", default_load = "comments")]
pub struct Thing {
    pub id: Id<Thing>,
}

fn main() {}
