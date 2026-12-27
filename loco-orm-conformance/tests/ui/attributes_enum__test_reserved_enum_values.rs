// enum_test.rb:548 `enum :status_0, [:new]` (and `valid`, `save`, `id`, `public`, `private`, `protected`, `name`, `superclass`) raises
// `ArgumentError` ("You tried to define an enum named .. on the model .., but this will generate a class method \"new\", which is
// already defined by Active Record"). `#[db_enum(.., on(..))]` refuses the same value names at compile time, with that sentence (D3116).
// `proposed`, a value `status` already has, is a second scope of the same name.

use loco_orm::prelude::*;

#[db_enum(int, on(Book::status))]
pub enum Status {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

#[db_enum(int, on(Book::status_0))]
pub enum Status0 {
    New = 0,
}

#[db_enum(int, on(Book::status_1))]
pub enum Status1 {
    Valid = 0,
}

#[db_enum(int, on(Book::status_2))]
pub enum Status2 {
    Save = 0,
}

#[db_enum(int, on(Book::status_3))]
pub enum Status3 {
    Proposed = 0,
}

#[db_enum(int, on(Book::status_4))]
pub enum Status4 {
    Public = 0,
}

#[db_enum(int, on(Book::status_5))]
pub enum Status5 {
    Private = 0,
}

#[db_enum(int, on(Book::status_6))]
pub enum Status6 {
    Protected = 0,
}

#[db_enum(int, on(Book::status_7))]
pub enum Status7 {
    Name = 0,
}

#[db_enum(int, on(Book::status_8))]
pub enum Status8 {
    Superclass = 0,
}

#[db_enum(int, on(Book::status_9))]
pub enum Status9 {
    Id = 0,
}

#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book, i32>,
    #[column(default)]
    pub status: Option<Status>,
    #[column(default)]
    pub status_0: Option<Status0>,
    #[column(default)]
    pub status_1: Option<Status1>,
    #[column(default)]
    pub status_2: Option<Status2>,
    #[column(default)]
    pub status_3: Option<Status3>,
    #[column(default)]
    pub status_4: Option<Status4>,
    #[column(default)]
    pub status_5: Option<Status5>,
    #[column(default)]
    pub status_6: Option<Status6>,
    #[column(default)]
    pub status_7: Option<Status7>,
    #[column(default)]
    pub status_8: Option<Status8>,
    #[column(default)]
    pub status_9: Option<Status9>,
}

fn main() {}
