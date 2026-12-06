//! Unit I3 (D186): models of the `insert_all_test` remainder.
//!
//! - `BookI3` is `books` read through a `belongs_to :author` / `has_many :books` pair
//!   (`author.books.insert_all!`), with the string columns the rows write.
//! - `JsonBook` is `Book` with `serialize :name, coder: JSON` (the JSON text of the array).
//! - `ReadonlyNameBook` is `attr_readonly :name`.
//! - `ShipOff` is `Ship` with `Ship.record_timestamps = false`; `StampedShip` (p1) is the same
//!   table with the default.
//! - `StampedDeveloper` is `Developer` whose timestamps are the `legacy_*` columns Rails
//!   aliases (`alias_attribute :created_at, :legacy_created_at`).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` (`author.rb`): `has_many :books`.
#[model(table = "authors")]
#[has_many(books: BookI3, foreign_key = author_id)]
pub struct AuthorI3 {
    pub id: Id<AuthorI3>,
    pub name: String,
}
crate::ser_model!(AuthorI3);

/// `Book` with the columns `author.books.insert_all!` writes.
#[model(table = "books")]
pub struct BookI3 {
    pub id: Id<BookI3, i32>,
    pub author_id: Option<Id<AuthorI3>>,
    pub name: Option<String>,
    pub isbn: Option<String>,
    pub format: Option<String>,
}
crate::ser_model!(BookI3);

/// `Book` whose `name` is serialised as JSON (`serialize :name, coder: JSON`): the column holds the
/// JSON text, which the port writes and reads itself (a `Json<T>` column is `jsonb` on PostgreSQL).
#[model(table = "books")]
pub struct JsonBook {
    pub id: Id<JsonBook, i32>,
    pub name: Option<String>,
}
crate::ser_model!(JsonBook);

/// `ReadonlyNameBook` (`book.rb`): `attr_readonly :name`.
#[model(table = "books")]
pub struct ReadonlyNameBook {
    pub id: Id<ReadonlyNameBook, i32>,
    #[column(readonly)]
    pub name: Option<String>,
}
crate::ser_model!(ReadonlyNameBook);

/// `Ship` with `Ship.record_timestamps = false`: the stamps stay out unless a write asks.
#[model(table = "ships", record_timestamps = false)]
pub struct ShipOff {
    pub id: Id<ShipOff>,
    pub name: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(ShipOff);

/// `Developer` with `created_at`, `created_on`, `updated_at` and `updated_on` aliased to the
/// `legacy_*` columns.
#[model(table = "developers")]
pub struct StampedDeveloper {
    pub id: Id<StampedDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    #[timestamp(created)]
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(created)]
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(StampedDeveloper);
