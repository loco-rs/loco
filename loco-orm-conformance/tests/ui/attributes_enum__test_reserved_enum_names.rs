// enum_test.rb:529 `enum :column, ["value_0"]` raises `ArgumentError` ("You tried to define an enum named \"column\" on the model ..,
// but this will generate a class method \"columns\", which is already defined by Active Record"); `logger` and `attributes` likewise.
// Each of the three is refused at compile time with that sentence (D3116).

use loco_orm::prelude::*;

#[db_enum(int, on(Book::column))]
pub enum Column {
    Value0 = 0,
}

#[db_enum(int, on(Book::logger))]
pub enum Logger {
    Value1 = 0,
}

#[db_enum(int, on(Book::attributes))]
pub enum Attributes {
    Value2 = 0,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub column: Option<Column>,
    #[column(default)]
    pub logger: Option<Logger>,
    #[column(default)]
    pub attributes: Option<Attributes>,
}

fn main() {}
