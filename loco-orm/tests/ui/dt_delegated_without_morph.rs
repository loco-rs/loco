// A delegated type reads a `#[morph_to]` field: `entries` has none named `entryable`.
use loco_orm::prelude::*;

#[model(table = "messages")]
pub struct Message {
    pub id: Id<Message>,
}

#[model(table = "entries")]
#[delegated_type(entryable(Message))]
pub struct Entry {
    pub id: Id<Entry>,
    pub entryable_id: i64,
}

fn main() {}
