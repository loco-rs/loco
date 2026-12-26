//! Unit AS (D204): the `PreloaderTest#test_preload_group_with_klass` models.
//!
//! `Author` (`has_many :books`, `belongs_to :published_author`) and `PublishedAuthor`
//! (`has_many :books, class_name: "PublishedBook"`) are both over `authors`; `Book` and
//! `PublishedBook` are both over `books`, so one table's rows are read as two classes.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author`: `has_many :books`, `belongs_to :published_author`.
#[model(table_name = "authors")]
#[has_many(books: Book, foreign_key = author_id)]
#[belongs_to(published_author: PublishedAuthor, foreign_key = published_author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub published_author_id: Option<Id<PublishedAuthor>>,
}
crate::ser_model!(Author);

/// `PublishedAuthor`: `has_many :books, class_name: "PublishedBook", foreign_key: :author_id`.
#[model(table_name = "authors")]
#[has_many(books: PublishedBook, foreign_key = author_id)]
pub struct PublishedAuthor {
    pub id: Id<PublishedAuthor>,
    pub name: String,
}
crate::ser_model!(PublishedAuthor);

/// `Book`.
#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<i64>,
    pub name: Option<String>,
    pub isbn: Option<String>,
}
crate::ser_model!(Book);

/// `PublishedBook < ActiveRecord::Base`, over `books`.
#[model(table_name = "books")]
pub struct PublishedBook {
    pub id: Id<PublishedBook>,
    pub author_id: Option<i64>,
    pub name: Option<String>,
    pub isbn: Option<String>,
}
crate::ser_model!(PublishedBook);
