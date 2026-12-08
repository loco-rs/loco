use loco_orm::prelude::*;

// `PartialRow::set` assigns a `belongs_to`: a `has_one` keeps its foreign key on the other side.
#[model(table = "ui_orders")]
#[has_one(book: Book)]
pub struct Order {
    pub id: Id<Order>,
}

#[model(table = "ui_books")]
pub struct Book {
    pub id: Id<Book>,
    pub order_id: Id<Order>,
}

fn main() {
    let book = Book::new().order_id(Id::new(1));
    Order::new().set(Order::book, &book);
}
