use loco_orm::prelude::*;

// The key lists its fields in the order the struct declares them.
#[model(key = (id, author_id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
}

fn main() {}
