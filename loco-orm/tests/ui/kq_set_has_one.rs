use loco_orm::prelude::*;

// `.set(relation, &record)` assigns a `belongs_to`: a `has_one` keeps its foreign key on the other side.
#[model(table_name = "ui_orders")]
#[has_one(book: Book)]
pub struct Order {
    pub id: Id<Order>,
}

#[model(table_name = "ui_books")]
pub struct Book {
    pub id: Id<Book>,
    pub order_id: Id<Order>,
}

// A real stored `Book`, so the only error is the `has_one`.
fn probe(book: &Book) {
    Order::new().set(Order::book, book);
}

fn main() {}
