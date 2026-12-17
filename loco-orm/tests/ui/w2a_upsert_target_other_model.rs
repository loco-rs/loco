use loco_orm::prelude::*;

#[model]
pub struct Book {
    pub id: Id<Book>,
    pub isbn: String,
}

#[model]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

fn main() {
    let _ = Book::upsert(Book::new().set(Book::isbn, "1")).on_conflict(Shop::name);
}
