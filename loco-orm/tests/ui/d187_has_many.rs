use loco_orm::prelude::*;

#[model]
pub struct Page {
    pub id: Id<Page>,
    pub book_author: i64,
    pub book_id: i64,
}

#[model(primary_key = (author_id, id))]
#[has_many(pages: Page)]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
}

fn main() {}
