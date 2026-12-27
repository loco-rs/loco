use loco_orm::prelude::*;

// A `created_at` that Loco must not manage may have any column type.
#[model]
pub struct Event {
    pub id: Id<Event>,
    #[timestamp(none)]
    pub created_at: i64,
    pub updated_at: Timestamp,
}

fn main() {}
