use loco_orm::prelude::*;

#[model(table_name = "ms_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
}

// A projection is one expression or a tuple of up to 16 (SPEC §4.6): seventeen do not compile.
#[allow(dead_code)]
fn case() {
    let _ = Thing::query().select((
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::id,
        Thing::name,
    ));
}

fn main() {}
