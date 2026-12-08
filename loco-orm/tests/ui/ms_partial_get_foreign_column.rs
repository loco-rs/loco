use loco_orm::prelude::*;

#[model(table = "ms_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
}

#[model(table = "ms_others")]
pub struct Other {
    pub id: Id<Other>,
    pub label: String,
}

// A `Partial<Thing>` is read by the columns of `Thing`.
#[allow(dead_code)]
fn case(row: &loco_orm::Partial<Thing>) {
    let _ = row.get(Other::label);
}

fn main() {}
