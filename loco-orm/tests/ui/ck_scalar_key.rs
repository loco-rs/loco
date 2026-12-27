use loco_orm::prelude::*;

#[model(table_name = "ui_books", primary_key = (author_id, id))]
pub struct Book {
    pub author_id: i64,
    pub id: i64,
}

// `Cpk::Book.destroy(ids)` with the first element of each key raises RecordNotFound in Rails;
// a key is the tuple of its components, a bare integer is not one.
async fn probe(db: &impl loco_orm::Executor) -> loco_orm::Result<Book> {
    Book::find(1_i64).on(db).await
}

fn main() {}
