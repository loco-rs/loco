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
#[model(table_name = "people")]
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
#[model(table_name = "readers")]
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

// ---- ships / ship_parts: `<<` stamps `updated_at`, `clear` does not (D128, D575) ----------------

/// `Ship` with every column of `ships`: `has_many :parts, class_name: "ShipPart"`.
#[model(table_name = "ships")]
#[has_many(parts: EaShipPart, foreign_key = ship_id)]
pub struct EaShip {
    pub id: Id<EaShip>,
    pub name: Option<String>,
    pub pirate_id: Option<i32>,
    pub developer_id: Option<i64>,
    pub update_only_pirate_id: Option<i32>,
    #[column(default)]
    pub treasures_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(EaShip);

/// `ShipPart` with `updated_at` managed (`belongs_to :ship`).
#[model(table_name = "ship_parts")]
#[belongs_to(ship: EaShip, foreign_key = ship_id)]
pub struct EaShipPart {
    pub id: Id<EaShipPart>,
    pub name: Option<String>,
    pub ship_id: Option<Id<EaShip>>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(EaShipPart);

// ---- a failed COMMIT: after_rollback, not after_commit (transaction_callbacks L311, D163) -------

/// What the callbacks of [`EaFcChild`] heard, in order.
pub static FC_HISTORY: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

/// A row of `ea_fc_children` whose `before_commit` raises, as Rails' stubbed `tx.commit` does
/// (`def tx.commit = raise`): the `COMMIT` is not issued and the transaction rolls back.
///
/// `after_commit` and `after_rollback` record what they hear.
#[model(table_name = "ea_fc_children", callbacks)]
pub struct EaFcChild {
    pub id: Id<EaFcChild>,
    pub parent_id: i32,
}
crate::ser_model!(EaFcChild);

impl Callbacks for EaFcChild {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.try_before_commit(|_, _| Err(loco_orm::Error::Configuration("commit failed".into())));
        chain.after_commit(|_, _| FC_HISTORY.lock().unwrap().push("after_commit"));
        chain.after_rollback(|_, _| FC_HISTORY.lock().unwrap().push("after_rollback"));
    }
}
