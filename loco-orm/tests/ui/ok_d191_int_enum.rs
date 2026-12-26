use loco_orm::prelude::*;

#[db_enum(int)]
pub enum LastRead {
    Unread = 0,
    Reading = 2,
    Read = 3,
}

#[model(table_name = "ui_books")]
pub struct Book {
    pub id: Id<Book>,
    pub last_read: LastRead,
}

fn main() {
    Book::filter(Book::last_read.eq(LastRead::Reading));
}
