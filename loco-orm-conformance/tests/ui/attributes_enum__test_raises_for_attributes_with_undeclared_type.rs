// enum_test.rb:1136 `enum :typeless_genre, [:adventure, :comic]` on a column the model declares no type for raises
// `RuntimeError` ("Undeclared attribute type for enum 'typeless_genre' in Book"). `on(Book::typeless_genre)` names a
// column of the model, so a column without a declared type has nothing to bind and does not compile (D3113).

use loco_orm::prelude::*;

#[db_enum(int, on(Book::typeless_genre))]
pub enum Genre {
    Adventure = 0,
    Comic = 1,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
}

fn main() {}
// probe-expects: E0599
