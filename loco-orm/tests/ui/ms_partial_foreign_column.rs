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

// `select_partial` names columns of the query's own model (a partial `Thing`): a column of
// another model does not compile.
#[allow(dead_code)]
fn case() {
    let _ = Thing::query().select_partial((Thing::id, Other::label));
}

fn main() {}
