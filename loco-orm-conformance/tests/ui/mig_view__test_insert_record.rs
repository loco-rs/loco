// view_test.rb:186 `PrintedBook.create!` on a database view raises (the view is read only). A
// `#[model(view)]` is not `Writable`, so it has no create shape (`new`).

use loco_orm::prelude::*;

#[model(view, table_name = "printed_books")]
pub struct PrintedBook {
    pub name: String,
    pub status: i32,
}

fn write() {
    let _ = PrintedBook::new().name("Rails in Action");
}

fn main() {}
