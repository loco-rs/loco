use loco_orm::prelude::*;

#[model(table = "ms_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
}

// `order_by` takes one term or a tuple of up to 8 (SPEC §4.6): nine terms do not compile.
#[allow(dead_code)]
fn case() {
    let _ = Thing::query().order_by((
        Thing::id.asc(),
        Thing::name.asc(),
        Thing::id.desc(),
        Thing::name.desc(),
        Thing::id.asc(),
        Thing::name.asc(),
        Thing::id.desc(),
        Thing::name.desc(),
        Thing::id.asc(),
    ));
}

fn main() {}
