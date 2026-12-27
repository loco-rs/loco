// enum_test.rb:600 `enum :logger, [:value]` raises `ArgumentError` whose text says "will generate an instance method" (a class method for
// `column`): the sentence names the kind of method the name would shadow (D3116).

use loco_orm::prelude::*;

#[db_enum(int, on(Book::column))]
pub enum Column {
    Value = 0,
}

#[db_enum(int, on(Book::logger))]
pub enum Logger {
    Other = 0,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub column: Option<Column>,
    #[column(default)]
    pub logger: Option<Logger>,
}

fn main() {}
