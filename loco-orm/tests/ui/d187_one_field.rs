use loco_orm::prelude::*;

// A composite key names two to four fields.
#[model(primary_key = (author_id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
}

fn main() {}
