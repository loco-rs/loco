// enum_test.rb:600 `enum :logger, [:value]` raises `ArgumentError` whose text says "will generate an instance method" (a class method for
// `column`): the sentence names the kind of method the name would shadow (D3116).

use loco_orm::prelude::*;

#[db_enum(int, on(Book::logger))]
pub enum Kind {
    Value = 0,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub logger: Option<Kind>,
}

fn main() {}
