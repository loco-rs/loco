use loco_orm::prelude::*;

#[model(key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: Option<i64>,
}

fn main() {}
