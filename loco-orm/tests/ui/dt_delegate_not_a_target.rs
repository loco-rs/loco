// A delegated type reads a closed set the `#[polymorphic]` field declares: `Other` is not one of its targets.
use loco_orm::prelude::*;

#[model(table_name = "messages")]
pub struct Message {
    pub id: Id<Message>,
}

#[model(table_name = "others")]
pub struct Other {
    pub id: Id<Other>,
}

#[model(table_name = "entries")]
#[delegated_type(entryable(Message, Other))]
pub struct Entry {
    pub id: Id<Entry>,
    #[polymorphic(Message)]
    pub entryable: EntryEntryable,
}

fn main() {}
