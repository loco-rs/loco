//! Unit EA (D525-D529): models of the aliased eager-load and group-by-association ports.
//!
//! - `AuthorAddressesAuthors` is `author_addresses` read a second time, under the name Rails
//!   gives the second path of `Post.includes(author: :author_address, authors: :author_address)`.
#![allow(missing_docs)]

use super::j1::AuthorAddress;

loco_orm::alias!(
    /// Rails' `author_addresses_authors`: the second read of `author_addresses`.
    pub AuthorAddressesAuthors = AuthorAddress as "author_addresses_authors"
);

// ---- people: `includes(:readers, :primary_contact, :number1_fan)` (eager_test L1019) ------------

use loco_orm::prelude::*;

/// `Person` (`person.rb`): `has_many :readers`, `belongs_to :primary_contact` and `:number1_fan`
/// (both the table itself, so each is read under the alias Rails gives it).
#[model(table = "people")]
#[has_many(readers: EaReader, foreign_key = person_id)]
#[belongs_to(primary_contact: EaPerson, foreign_key = primary_contact_id)]
#[belongs_to(number1_fan: EaPerson, foreign_key = number1_fan_id)]
pub struct EaPerson {
    pub id: Id<EaPerson>,
    pub first_name: String,
    pub primary_contact_id: Option<Id<EaPerson>>,
    #[column(max_len = 1)]
    pub gender: Option<String>,
    pub number1_fan_id: Option<Id<EaPerson>>,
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
crate::ser_model!(EaPerson);

/// `Reader` (`reader.rb`) as `people` reads it.
#[model(table = "readers")]
#[belongs_to(person: EaPerson, foreign_key = person_id)]
pub struct EaReader {
    pub id: Id<EaReader>,
    pub post_id: i64,
    pub person_id: Id<EaPerson>,
    #[column(default)]
    pub skimmer: Option<bool>,
    pub first_post_id: Option<i32>,
}
crate::ser_model!(EaReader);

loco_orm::alias!(pub PrimaryContactsPeople = EaPerson as "primary_contacts_people");
loco_orm::alias!(pub Number1FansPeople = EaPerson as "number1_fans_people");
