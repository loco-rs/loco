use loco_orm::prelude::*;

#[model]
pub struct Event {
    pub id: Id<Event>,
    pub created_at: i64,
}

fn main() {}
