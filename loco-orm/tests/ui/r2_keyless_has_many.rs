// `has_many` reads the source's key, so a model without one cannot declare it;
// nor can a `#[key]` field sit on a `key = none` model.
use loco_orm::prelude::*;

#[model(table = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub event_id: i64,
}

#[model(table = "events", key = none)]
#[has_many(items: Item)]
pub struct Event {
    pub name: String,
}

#[model(table = "logs", key = none)]
pub struct Log {
    #[key]
    pub number: i64,
}

fn main() {}
