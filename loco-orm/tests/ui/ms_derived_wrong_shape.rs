use loco_orm::prelude::*;
use loco_orm::sql::count;

#[model(table = "ms_things")]
pub struct Thing {
    pub id: Id<Thing>,
    pub name: String,
}

#[model(table = "ms_tally")]
pub struct Tally {
    #[key]
    pub n: i64,
    pub label: String,
}

// A derived table's select returns the shape model's fields in order.
#[allow(dead_code)]
fn case() {
    let _ = Query::<Tally>::derived(Thing::query().select((Thing::name, count())));
}

fn main() {}
