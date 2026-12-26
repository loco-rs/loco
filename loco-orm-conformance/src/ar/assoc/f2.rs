//! Unit F2: the fixture models of `has_many_associations_test.rb`. Each model is its own struct over a fixture table, with the
//! associations of the Rails class restricted to what a port reads. Rulings (D104):
//! - A relation's owner and its foreign keys share one id type, so every class whose
//!   `dependent:` option a port exercises (`DependentFirm`,
//!   `RestrictedWithExceptionFirm`, `Topic`) has its own children structs over the same table
//!   (STI is the base table, R05). A struct that is compared as a whole record (`DepCompany`,
//!   `DepAccount`) carries every column of its table.
//! - `dependent: :destroy` is `dependent = delete` (each child through its own delete, hooks and
//!   dependents run); `:delete_all` is `delete_all`; Rails' `nil` is the absence of the option.
//! - A callback that raises or aborts (`FunkyBulb`, `PostWithErrorDestroying`) is a
//!   `before_destroy` hook.
#![allow(missing_docs)]

use loco_orm::prelude::*;

// ---- DependentFirm: dependent: :nullify ----------------------------------------------------

/// `DependentFirm`: `has_one :account, dependent: :nullify` and `has_many :companies,
/// foreign_key: "client_of", dependent: :nullify`.
#[model(table_name = "companies")]
#[has_one(account: DepAccount, foreign_key = firm_id, dependent = nullify)]
#[has_many(companies: DepCompany, foreign_key = client_of, dependent = nullify)]
pub struct DependentFirm {
    pub id: Id<DependentFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(DependentFirm);

/// A whole `Account` row (compare it through `AsRails`).
#[model(table_name = "accounts")]
pub struct DepAccount {
    pub id: Id<DepAccount>,
    pub firm_id: Option<Id<DependentFirm>>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(DepAccount);

/// A whole `Company` row (compare it through `AsRails`).
#[model(table_name = "companies")]
pub struct DepCompany {
    pub id: Id<DepCompany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<DependentFirm>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(DepCompany);

// ---- RestrictedWithExceptionFirm -----------------------------------------------------------

/// `RestrictedWithExceptionFirm`: `has_many :companies, foreign_key: "client_of", dependent:
/// :restrict_with_exception` (its `has_one :account` is not read).
#[model(table_name = "companies")]
#[has_many(companies: RestrictedChild, foreign_key = client_of, dependent = restrict)]
pub struct RestrictedWithExceptionFirm {
    pub id: Id<RestrictedWithExceptionFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(RestrictedWithExceptionFirm);

#[model(table_name = "companies")]
pub struct RestrictedChild {
    pub id: Id<RestrictedChild>,
    pub name: Option<String>,
    pub client_of: Option<Id<RestrictedWithExceptionFirm>>,
}
crate::ser_model!(RestrictedChild);

// ---- Car, FunkyBulb, Engine ------------------------------------------------------------------

/// `Car`: `has_many :funky_bulbs, dependent: :destroy` (`car.rb`), `has_many :engines`.
#[model(table_name = "cars")]
#[has_many(funky_bulbs: FunkyBulb, foreign_key = car_id)]
#[has_many(engines: Engine, foreign_key = car_id)]
pub struct Car {
    pub id: Id<Car>,
    pub name: Option<String>,
    pub engines_count: Option<i32>,
    pub bulbs_count: Option<i32>,
    #[column(default)]
    pub wheels_count: i32,
    #[column(default)]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(Car);

/// `FunkyBulb < Bulb`: `before_destroy { raise "before_destroy was called" }`. The table's key
/// column is `ID`.
#[model(table_name = "bulbs", callbacks)]
#[belongs_to(car: Car)]
pub struct FunkyBulb {
    #[column(name = "ID")]
    pub id: Id<FunkyBulb>,
    pub car_id: Option<Id<Car>>,
    pub name: Option<String>,
}
crate::ser_model!(FunkyBulb);

impl Callbacks for FunkyBulb {
    fn before_destroy(&self) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Delete))
    }
}

/// `Engine`: `belongs_to :my_car, class_name: "Car", foreign_key: "car_id", counter_cache:
/// :engines_count`.
#[model(table_name = "engines")]
#[belongs_to(my_car: Car, foreign_key = car_id, counter_cache = engines_count)]
pub struct Engine {
    pub id: Id<Engine>,
    pub car_id: Option<Id<Car>>,
}
crate::ser_model!(Engine);

// ---- Topic / Reply: counter cache over parent_id --------------------------------------------

/// `Topic`: `has_many :replies, dependent: :destroy` over `parent_id`.
#[model(table_name = "topics")]
#[has_many(replies: Reply, foreign_key = parent_id, dependent = delete)]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    #[column(default)]
    pub replies_count: Option<i32>,
}
crate::ser_model!(Topic);

/// `Reply < Topic`: `belongs_to :topic, foreign_key: "parent_id", counter_cache: true`.
#[model(table_name = "topics")]
#[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
pub struct Reply {
    pub id: Id<Reply>,
    pub title: Option<String>,
    pub parent_id: Option<Id<Topic>>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(Reply);

// ---- Post / Comment: a counter cache named `legacy_comments_count` ---------------------------

/// `Post#comments` with the counter cache of `Comment#post` (`legacy_comments_count`).
#[model(table_name = "posts")]
#[has_many(comments: CountedComment, foreign_key = post_id)]
pub struct CountedPost {
    pub id: Id<CountedPost>,
    pub title: String,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
}
crate::ser_model!(CountedPost);

#[model(table_name = "comments")]
#[belongs_to(post: CountedPost, counter_cache = legacy_comments_count)]
pub struct CountedComment {
    pub id: Id<CountedComment>,
    pub post_id: Id<CountedPost>,
    pub body: String,
}
crate::ser_model!(CountedComment);

// ---- Ship / Treasure: a conventionally named counter column without the option ---------------

/// `Ship#treasures` has a `treasures_count` column but no `counter_cache` option on
/// `Treasure#ship`.
#[model(table_name = "ships")]
#[has_many(treasures: Treasure, foreign_key = ship_id)]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    #[column(default)]
    pub treasures_count: Option<i32>,
}
crate::ser_model!(Ship);

#[model(table_name = "treasures")]
#[belongs_to(ship: Ship)]
pub struct Treasure {
    pub id: Id<Treasure>,
    pub name: Option<String>,
    pub ship_id: Option<Id<Ship>>,
}
crate::ser_model!(Treasure);

// ---- AuthorWithErrorDestroyingAssociation ----------------------------------------------------

/// `AuthorWithErrorDestroyingAssociation`: `has_many :posts_with_error_destroying,
/// dependent: :destroy`.
#[model(table_name = "authors")]
#[has_many(posts_with_error_destroying: PostWithErrorDestroying, foreign_key = author_id, dependent = delete)]
pub struct AuthorWithErrorDestroyingAssociation {
    pub id: Id<AuthorWithErrorDestroyingAssociation>,
    pub name: String,
}
crate::ser_model!(AuthorWithErrorDestroyingAssociation);

/// `PostWithErrorDestroying`: `before_destroy -> { throw :abort }`.
#[model(table_name = "posts", callbacks)]
pub struct PostWithErrorDestroying {
    pub id: Id<PostWithErrorDestroying>,
    pub author_id: Option<Id<AuthorWithErrorDestroyingAssociation>>,
    pub title: String,
}
crate::ser_model!(PostWithErrorDestroying);

impl Callbacks for PostWithErrorDestroying {
    fn before_destroy(&self) -> Result<()> {
        Err(Error::aborted::<Self>(Op::Delete))
    }
}
