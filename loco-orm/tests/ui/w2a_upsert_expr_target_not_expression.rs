use loco_orm::prelude::*;

#[model]
pub struct Book {
    pub id: Id<Book>,
    pub isbn: String,
}

fn main() {
    let _ = Book::upsert(Book::new().set(Book::isbn, "1")).on_conflict_expr("lower(isbn)");
}
