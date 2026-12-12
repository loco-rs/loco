use loco_orm::prelude::*;

#[model(key = (author_id, nope))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
}

fn main() {}
