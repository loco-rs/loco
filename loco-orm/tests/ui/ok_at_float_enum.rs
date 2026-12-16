use loco_orm::prelude::*;

#[db_enum(float)]
pub enum Rating {
    #[stored(0.0)]
    Low,
    #[stored(0.5)]
    Medium,
    #[stored(1.0)]
    High,
}

#[model(table_name = "ui_books")]
pub struct Book {
    pub id: Id<Book>,
    pub rating: Rating,
}

fn main() {
    Book::filter(Book::rating.eq(Rating::Medium));
}
