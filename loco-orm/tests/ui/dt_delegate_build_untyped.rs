// `Entry::build_entryable` takes the typed class, not the type column's text.
use loco_orm::prelude::*;

#[model(table_name = "messages")]
pub struct Message {
    pub id: Id<Message>,
}

#[model(table_name = "entries")]
#[delegated_type(entryable(Message))]
pub struct Entry {
    pub id: Id<Entry>,
    #[polymorphic(Message)]
    pub entryable: EntryEntryable,
}

fn main() {
    let _ = Entry::build_entryable("Message");
}
