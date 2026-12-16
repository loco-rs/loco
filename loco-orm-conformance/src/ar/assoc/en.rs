//! Unit EN (D191): models for the rows that read an integer-backed enum (`#[db_enum(int)]`),
//! named for the `calculations_test` / `associations_test` models they stand in for.
#![allow(missing_docs)]

use crate::int_enums::{CompanyStatus, LastRead};
use loco_orm::prelude::*;

/// `AuthorAddress` (`author_address.rb`): `has_one :author`.
#[model(table_name = "author_addresses")]
#[has_one(author: EnAuthor, foreign_key = author_address_id)]
pub struct EnAuthorAddress {
    pub id: Id<EnAuthorAddress>,
}
crate::ser_model!(EnAuthorAddress);

/// `Author` with `has_many :topics, primary_key: :name, foreign_key: :author_name` and
/// `has_many :books`.
#[model(table_name = "authors")]
#[has_many(topics: EnTopic, foreign_key = author_name, primary_key = name)]
#[has_many(books: EnBook, foreign_key = author_id)]
pub struct EnAuthor {
    pub id: Id<EnAuthor>,
    pub name: String,
    pub author_address_id: Option<Id<EnAuthorAddress>>,
}
crate::ser_model!(EnAuthor);

/// `Topic`: `last_read` is a date here, the name `Book.last_read` also has.
#[model(table_name = "topics")]
pub struct EnTopic {
    pub id: Id<EnTopic>,
    pub author_name: Option<String>,
    pub last_read: Option<Date>,
}
crate::ser_model!(EnTopic);

/// `Book` (`book.rb`): `enum :last_read, { unread: 0, reading: 2, read: 3, forgotten: nil }`.
#[model(table_name = "books")]
pub struct EnBook {
    pub id: Id<EnBook, i32>,
    pub author_id: Option<Id<EnAuthor>>,
    pub format: Option<String>,
    #[column(default)]
    pub last_read: Option<LastRead>,
}
crate::ser_model!(EnBook);

/// `Company` with every column of its table (`Company.pluck` without a column list).
#[model(table_name = "companies")]
pub struct EnCompany {
    pub id: Id<EnCompany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<CompanyStatus>,
}
crate::ser_model!(EnCompany);

// ---- memberships: an STI family discriminated by an integer enum ------------------------------

/// `Membership`'s `enum :type, %i(Membership CurrentMembership SuperMembership
/// SelectedMembership TenantMembership)`: the class of a row is its index.
#[db_enum(int)]
pub enum MembershipKind {
    Membership = 0,
    CurrentMembership = 1,
    SuperMembership = 2,
    SelectedMembership = 3,
    TenantMembership = 4,
}

/// `Club` (`club.rb`): `has_many :memberships`, `has_many :members, through: :memberships`.
#[model(table_name = "clubs")]
#[has_many(memberships: EnMembership, foreign_key = club_id)]
#[has_many(members: EnMember, through = memberships, source = member)]
pub struct EnClub {
    pub id: Id<EnClub>,
    pub name: Option<String>,
}
crate::ser_model!(EnClub);

/// `SuperClub` (`club.rb`): the same table, `has_many :memberships, class_name:
/// "SuperMembership"` and `has_many :members, through: :memberships`.
#[model(table_name = "clubs")]
#[has_many(memberships: EnSuperMembership, foreign_key = club_id)]
#[has_many(members: EnMember, through = memberships, source = member)]
pub struct SuperClub {
    pub id: Id<SuperClub>,
    pub name: Option<String>,
}
crate::ser_model!(SuperClub);

/// `Member`: the columns the records of the traces carry.
#[model(table_name = "members")]
pub struct EnMember {
    pub id: Id<EnMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(EnMember);

/// `Membership`, the base of the family: no condition on `type`.
#[model(table_name = "memberships", sti(column = type_))]
#[belongs_to(club: EnClub)]
#[belongs_to(member: EnMember)]
pub struct EnMembership {
    pub id: Id<EnMembership>,
    pub club_id: Option<Id<EnClub>>,
    pub member_id: Option<Id<EnMember>>,
    #[column(name = "type")]
    pub type_: Option<MembershipKind>,
}
crate::ser_model!(EnMembership);

/// `SuperMembership < Membership`.
#[model(table_name = "memberships", sti(column = type_, kinds = [MembershipKind::SuperMembership]))]
#[belongs_to(member: EnMember)]
pub struct EnSuperMembership {
    pub id: Id<EnSuperMembership>,
    pub club_id: Option<i64>,
    pub member_id: Option<Id<EnMember>>,
    #[column(name = "type")]
    pub type_: MembershipKind,
}
crate::ser_model!(EnSuperMembership);

/// `CurrentMembership < Membership`.
#[model(table_name = "memberships", sti(column = type_, kinds = [MembershipKind::CurrentMembership]))]
pub struct EnCurrentMembership {
    pub id: Id<EnCurrentMembership>,
    pub club_id: Option<Id<EnClub>>,
    pub member_id: Option<Id<EnMember>>,
    #[column(name = "type")]
    pub type_: MembershipKind,
}
crate::ser_model!(EnCurrentMembership);

/// `SelectedMembership < Membership` (its `default_scope` only changes the select list).
#[model(table_name = "memberships", sti(column = type_, kinds = [MembershipKind::SelectedMembership]))]
pub struct EnSelectedMembership {
    pub id: Id<EnSelectedMembership>,
    pub club_id: Option<Id<EnClub>>,
    pub member_id: Option<Id<EnMember>>,
    #[column(name = "type")]
    pub type_: MembershipKind,
}
crate::ser_model!(EnSelectedMembership);

// ---- subscribers reading whole books ------------------------------------------------------------

/// `Subscriber` (keyed on `nick`): `has_many :subscriptions`, `has_many :books, through:
/// :subscriptions`, the books being the schema's whole `Book` (every enum column).
#[model(table_name = "subscribers")]
#[has_many(books: crate::schema::b::Book, through = subscriptions, source = book)]
#[has_many(subscriptions: EnSubscription, foreign_key = subscriber_id)]
pub struct EnSubscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
}
crate::ser_model!(EnSubscriber);

/// `Subscription`: `belongs_to :subscriber`, `belongs_to :book`.
#[model(table_name = "subscriptions")]
#[belongs_to(subscriber: EnSubscriber)]
#[belongs_to(book: crate::schema::b::Book)]
pub struct EnSubscription {
    pub id: Id<EnSubscription>,
    pub subscriber_id: Option<String>,
    pub book_id: Option<Id<crate::schema::b::Book, i32>>,
}
crate::ser_model!(EnSubscription);
