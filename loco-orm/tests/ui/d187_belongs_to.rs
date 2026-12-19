use loco_orm::prelude::*;

#[model(table_name = "ui_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
}

// A relation to a composite-key model is not built yet (D187): it would need two columns.
#[model]
#[belongs_to(book: Book)]
pub struct Page {
    pub id: Id<Page>,
    pub book_id: i64,
}

fn main() {}
