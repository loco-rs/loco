// enum_test.rb:600 defines `published!` on the class, then `enum :status, [..., :published]`: Rails lets the later
// generated method override the earlier one. A Rust type has one inherent method of each name: writing
// `set_published` next to the generated one is a duplicate definition (D3113); the application's own method takes
// another name.

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status))]
pub enum Status {
    Proposed = 0,
    Published = 2,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub status: Option<Status>,
}

impl Book {
    pub fn set_published(&self) -> &'static str {
        "do publish work..."
    }
}

fn main() {}
// probe-expects: E0592
