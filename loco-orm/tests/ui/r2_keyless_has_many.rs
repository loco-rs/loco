// `has_many` reads the source's key, so a model without one cannot declare it;
// nor can a `#[primary_key]` field sit on a `key = none` model.
use loco_orm::prelude::*;

#[model(table_name = "items")]
pub struct Item {
    pub id: Id<Item>,
    pub event_id: i64,
}

#[model(table_name = "events", primary_key = none)]
#[has_many(items: Item)]
pub struct Event {
    pub name: String,
}

#[model(table_name = "logs", primary_key = none)]
pub struct Log {
    #[primary_key]
    pub number: i64,
}

fn main() {}
