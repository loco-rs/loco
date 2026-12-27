// A delegated type reads a `#[polymorphic]` field: `entries` has none named `entryable`.
use loco_orm::prelude::*;

#[model(table_name = "messages")]
pub struct Message {
    pub id: Id<Message>,
}

#[model(table_name = "entries")]
#[delegated_type(entryable(Message))]
pub struct Entry {
    pub id: Id<Entry>,
    pub entryable_id: i64,
}

fn main() {}
