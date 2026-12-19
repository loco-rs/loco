// view_test.rb:178 `PrintedBook.first.update` on a database view raises (the view is read only).
// A `#[model(view)]` is not `Writable`, so a changeset over it does not compile.

use loco_orm::prelude::*;

#[model(view, table_name = "printed_books")]
pub struct PrintedBook {
    pub name: String,
    pub status: i32,
}

fn write(book: PrintedBook) {
    let _ = PrintedBook::filter(PrintedBook::status.eq(2)).change();
    let _ = book;
}

fn main() {}
