use loco_orm::prelude::*;
use loco_orm::sql::count;

#[model(table_name = "ms_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
}

// A partial record carries columns: an expression (an aggregate, a bind) is a typed `select`.
#[allow(dead_code)]
fn case() {
    let _ = Thing::query().select_partial((Thing::id, count()));
}

fn main() {}
