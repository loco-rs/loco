//! Unit F3: the models of the `associations/eager_test.rb` rows that no earlier unit wrote
//! (`Citation#reference_of`, `AuthorFavorite#favorite_author`, `Person#primary_contact`,
//! `AuthorAddress#author`, `Client#accounts`). Rulings (D105):
//! - A model that gives a Rails class one more relation than the shared model has is its own
//!   struct over the same table; the class name is not part of a comparison (`ser::record`
//!   compares attributes), so the structs are named for their role.
//! - `Book` is read only for its key: the one row that preloads it checks a count.
#![allow(missing_docs)]

use super::{Account, Author, Company};
use loco_orm::prelude::*;

/// `Book` (`book.rb`), key and name only.
#[model(table_name = "books")]
pub struct Book {
    pub id: Id<Book>,
    pub name: Option<String>,
}

/// `Citation` (`citation.rb`): `belongs_to :reference_of, class_name: "Book", foreign_key: :book2_id`.
#[model(table_name = "citations")]
#[belongs_to(reference_of: Book, foreign_key = book2_id)]
pub struct Citation {
    pub id: Id<Citation>,
    pub book1_id: Option<i64>,
    pub book2_id: Option<Id<Book>>,
    pub citation_id: Option<i64>,
}
crate::ser_model!(Citation);

/// `AuthorFavorite` (`author_favorite.rb`): `belongs_to :author`, `belongs_to :favorite_author,
/// class_name: "Author"`.
#[model(table_name = "author_favorites")]
#[belongs_to(author: Author)]
#[belongs_to(favorite_author: Author, foreign_key = favorite_author_id)]
pub struct AuthorFavorite {
    pub id: Id<AuthorFavorite>,
    pub author_id: Option<Id<Author>>,
    pub favorite_author_id: Option<Id<Author>>,
}
crate::ser_model!(AuthorFavorite);

/// `Person` (`person.rb`): `belongs_to :primary_contact`, `has_many :agents` over
/// `primary_contact_id`. `Person.males` is the filter `gender = 'M'`.
#[model(table_name = "people")]
#[belongs_to(primary_contact: Person, foreign_key = primary_contact_id)]
#[has_many(agents: Person, foreign_key = primary_contact_id)]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
    pub primary_contact_id: Option<Id<Person>>,
    #[column(max_len = 1)]
    pub gender: Option<String>,
    pub number1_fan_id: Option<i64>,
    #[column(default)]
    pub lock_version: i32,
    pub comments: Option<String>,
    #[column(default)]
    pub followers_count: Option<i32>,
    #[column(default)]
    pub friends_too_count: Option<i32>,
    pub best_friend_id: Option<i64>,
    pub best_friend_of_id: Option<i64>,
    #[column(default)]
    pub insures: i32,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub cars_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Person);

/// `AuthorAddress` (`author_address.rb`): `has_one :author`.
#[model(table_name = "author_addresses")]
#[has_one(author: AddressedAuthor, foreign_key = author_address_id)]
pub struct AuthorAddress {
    pub id: Id<AuthorAddress>,
}
crate::ser_model!(AuthorAddress);

/// `Author` seen from its address: `belongs_to :author_address`, `has_many :posts`.
#[model(table_name = "authors")]
#[has_many(posts: AddressedPost, foreign_key = author_id)]
pub struct AddressedAuthor {
    pub id: Id<AddressedAuthor>,
    pub name: String,
    pub author_address_id: Option<Id<AuthorAddress>>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(AddressedAuthor);

/// `Post` of an [`AddressedAuthor`].
#[model(table_name = "posts")]
#[belongs_to(author: AddressedAuthor)]
pub struct AddressedPost {
    pub id: Id<AddressedPost>,
    pub author_id: Option<Id<AddressedAuthor>>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(AddressedPost);

/// `Client` (`company.rb`) with `has_many :accounts, through: :firm` (`Firm#accounts` is a
/// `has_many`; the shared `Company` declares the `has_one` over the same key, which reads the
/// same rows).
#[model(table_name = "companies")]
// `belongs_to :firm` reads the STI class `Firm` (and its subclass `Agency`): a company of another type is no firm.
#[belongs_to(firm: Company, foreign_key = client_of, scope = |q| q.filter(Company::type_.in_list(["Firm", "Agency"])))]
#[has_many(accounts: Account, through = firm, source = account)]
pub struct Client {
    pub id: Id<Client>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<Company>>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<Company>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(Client);
