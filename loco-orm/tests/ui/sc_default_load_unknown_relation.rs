use loco_orm::prelude::*;

// `default_load` names relations the model declares: a name that is not one is a compile error,
// not a string checked when the first query runs.
#[model(table_name = "things", default_load = [missing])]
pub struct Thing {
    pub id: Id<Thing>,
}

fn main() {}
// probe-expects: E0425
