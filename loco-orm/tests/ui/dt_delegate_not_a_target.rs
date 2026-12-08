// A delegated type reads a closed set the `#[morph_to]` field declares: `Other` is not one of its targets.
use loco_orm::prelude::*;

#[model(table = "messages")]
pub struct Message {
    pub id: Id<Message>,
}

#[model(table = "others")]
pub struct Other {
    pub id: Id<Other>,
}

#[model(table = "entries")]
#[delegated_type(entryable(Message, Other))]
pub struct Entry {
    pub id: Id<Entry>,
    #[morph_to(Message)]
    pub entryable: EntryEntryable,
}

fn main() {}
