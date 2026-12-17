use loco_orm::prelude::*;
use loco_orm::expr::lower;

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
    let _ = Book::upsert(Book::new().set(Book::isbn, "1")).on_conflict_expr(lower(Shop::name));
}
