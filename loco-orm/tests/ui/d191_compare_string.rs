use loco_orm::prelude::*;

#[db_enum(int)]
pub enum LastRead {
    Unread = 0,
    Read = 3,
}

#[model(table_name = "ui_books")]
pub struct Book {
    pub id: Id<Book>,
    pub last_read: LastRead,
}

// Rails' `where(last_read: "read")` is a string; the column is the enum, not text.
fn main() {
    Book::filter(Book::last_read.eq("read"));
}
