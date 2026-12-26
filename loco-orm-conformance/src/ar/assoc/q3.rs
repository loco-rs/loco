//! Unit Q3 (D162): models of the deferred `finder_test`, `relations_test`, `update_all_test`
//! and `insert_all_test` rows, over the tables of the generated skeleton.
//!
//! - `implicit_order_column` is `#[model(implicit_order_column = [..])]`; a trailing `none` leaves
//!   the key out (Rails `["author_name", nil]`). `query_constraints` of a composite-key class
//!   is its ordering columns the same way.
//! - `composed_of` is `impl Composed<Customer> for Address` (D162).
//! - `alias_attribute :heading, :title` is a second name for the same column: an associated
//!   const of the same column type.
#![allow(missing_docs, non_upper_case_globals)]

use loco_orm::prelude::*;
use loco_orm::{AggregateInfo, Composed, ComposedNil, ComposedWrite, Part};

/// `class OrderedEdge < Edge; self.implicit_order_column = "source_id"` (no primary key).
#[model(table_name = "edges", primary_key = none, implicit_order_column = [source_id])]
pub struct OrderedEdge {
    pub source_id: i32,
    pub sink_id: i32,
}
crate::ser_model!(OrderedEdge);

/// `NonPrimaryKey.implicit_order_column = "created_at"`.
#[model(table_name = "non_primary_keys", primary_key = none, implicit_order_column = [created_at])]
pub struct NonPrimaryKeyOrdered {
    pub id: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
}
crate::ser_model!(NonPrimaryKeyOrdered);

macro_rules! topic_with_order {
    ($name:ident, [$($o:ident),*]) => {
        #[model(table_name = "topics", implicit_order_column = [$($o),*])]
        pub struct $name {
            pub id: Id<$name>,
            pub title: Option<String>,
            pub author_name: Option<String>,
            pub written_on: Option<NaiveDateTime>,
        }
        crate::ser_model!($name);
    };
}
// `Topic.implicit_order_column = "title"`, `["title", "author_name"]`, `["author_name", nil]`, `"id"`.
topic_with_order!(TopicByTitle, [title]);
topic_with_order!(TopicByTitleAuthor, [title, author_name]);
topic_with_order!(TopicByAuthorOnly, [author_name, none]);
topic_with_order!(TopicById, [id]);

/// `ClothingItem` has `query_constraints :clothing_type, :color`: `first` / `last` order by both.
#[model(table_name = "clothing_items", implicit_order_column = [clothing_type, color, none])]
pub struct ClothingItem {
    pub id: Id<ClothingItem>,
    pub clothing_type: Option<String>,
    pub color: Option<String>,
    pub description: Option<String>,
}
crate::ser_model!(ClothingItem);

/// `implicit_order_column = "color"` over the constraints: color, then type.
#[model(table_name = "clothing_items", implicit_order_column = [color, clothing_type, none])]
pub struct ClothingByColor {
    pub id: Id<ClothingByColor>,
    pub clothing_type: Option<String>,
    pub color: Option<String>,
}
crate::ser_model!(ClothingByColor);

/// `implicit_order_column = "description"` is prepended to the constraints.
#[model(table_name = "clothing_items", implicit_order_column = [description, clothing_type, color, none])]
pub struct ClothingByDescription {
    pub id: Id<ClothingByDescription>,
    pub clothing_type: Option<String>,
    pub color: Option<String>,
    pub description: Option<String>,
}
crate::ser_model!(ClothingByDescription);

/// `Customer` with its `composed_of` aggregations (`customer.rb`).
#[model(table_name = "customers")]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: Option<String>,
    #[column(default)]
    pub balance: Option<i32>,
    pub address_street: Option<String>,
    pub address_city: Option<String>,
    pub address_country: Option<String>,
    pub gps_location: Option<String>,
}
crate::ser_model!(Customer);

/// `Address` (`customer.rb`): `composed_of :address, mapping: [%w(address_street street), ..]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    pub street: String,
    pub city: String,
    pub country: String,
}

impl Composed<Customer> for Address {
    fn matches(&self) -> Cond<Customer> {
        Cond::all_of([
            Customer::address_street.eq(self.street.clone()),
            Customer::address_city.eq(self.city.clone()),
            Customer::address_country.eq(self.country.clone()),
        ])
    }
    fn blank() -> Cond<Customer> {
        Cond::all_of([
            Customer::address_street.is_null(),
            Customer::address_city.is_null(),
            Customer::address_country.is_null(),
        ])
    }
    fn compose(row: &Customer) -> Option<Self> {
        Some(Self {
            street: row.address_street.clone()?,
            city: row.address_city.clone()?,
            country: row.address_country.clone()?,
        })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("address")
            .map(Customer::address_street, "street")
            .map(Customer::address_city, "city")
            .map(Customer::address_country, "country")
            .allow_nil()
    }
}

impl ComposedWrite<Customer> for Address {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![
            Part::new(Customer::address_street, self.street.clone()),
            Part::new(Customer::address_city, self.city.clone()),
            Part::new(Customer::address_country, self.country.clone()),
        ]
    }
}

impl ComposedNil<Customer> for Address {
    fn nil() -> Vec<Part<Customer>> {
        vec![
            Part::null(Customer::address_street),
            Part::null(Customer::address_city),
            Part::null(Customer::address_country),
        ]
    }
}

/// `Money` (`customer.rb`): `composed_of :balance, class_name: "Money", mapping: %i(balance amount)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Money {
    pub amount: i32,
}

impl Composed<Customer> for Money {
    fn matches(&self) -> Cond<Customer> {
        Customer::balance.eq(self.amount)
    }
    fn blank() -> Cond<Customer> {
        Customer::balance.is_null()
    }
    fn compose(row: &Customer) -> Option<Self> {
        row.balance.map(|amount| Self { amount })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("balance").map(Customer::balance, "amount")
    }
}

impl ComposedWrite<Customer> for Money {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![Part::new(Customer::balance, self.amount)]
    }
}

/// `GpsLocation` (`customer.rb`): `composed_of :gps_location, allow_nil: true`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpsLocation {
    pub gps_location: String,
}

impl Composed<Customer> for GpsLocation {
    fn matches(&self) -> Cond<Customer> {
        Customer::gps_location.eq(self.gps_location.clone())
    }
    fn blank() -> Cond<Customer> {
        Customer::gps_location.is_null()
    }
    fn compose(row: &Customer) -> Option<Self> {
        row.gps_location
            .clone()
            .map(|gps_location| Self { gps_location })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("gps_location")
            .map(Customer::gps_location, "gps_location")
            .allow_nil()
    }
}

impl ComposedWrite<Customer> for GpsLocation {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![Part::new(Customer::gps_location, self.gps_location.clone())]
    }
}

impl ComposedNil<Customer> for GpsLocation {
    fn nil() -> Vec<Part<Customer>> {
        vec![Part::null(Customer::gps_location)]
    }
}

/// `assert_kind_of Address, value` records the class of the value.
macro_rules! ser_class {
    ($($t:ident),*) => {$(
        impl crate::ser::Ser for $t {
            fn ser(&self) -> serde_json::Value {
                serde_json::json!({ "__class": stringify!($t) })
            }
        }
    )*};
}
ser_class!(Address, Money, GpsLocation);

/// A Rails relation compared by its loaded records: `{"__relation": class, "records": [..]}`.
pub struct Relation<T>(pub &'static str, pub Vec<T>);

impl<T: crate::ser::Ser> crate::ser::Ser for Relation<T> {
    fn ser(&self) -> serde_json::Value {
        serde_json::json!({
            "__relation": self.0,
            "records": self.1.iter().map(crate::ser::Ser::ser).collect::<Vec<_>>(),
        })
    }
}

/// `Account` with `alias_attribute :available_credit, :credit_limit` (`account.rb`).
#[model(table_name = "accounts")]
pub struct AliasedAccount {
    pub id: Id<AliasedAccount>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(AliasedAccount);

impl AliasedAccount {
    /// `alias_attribute :available_credit, :credit_limit`: the same column under a second name.
    pub const available_credit: aliased_account::credit_limit = aliased_account::credit_limit;
}

/// `Topic` with `alias_attribute :heading, :title` (`topic.rb`).
#[model(table_name = "topics")]
pub struct AliasedTopic {
    pub id: Id<AliasedTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}
crate::ser_model!(AliasedTopic);

impl AliasedTopic {
    /// `alias_attribute :heading, :title`.
    pub const heading: aliased_topic::title = aliased_topic::title;
}

fn order_new_style(q: Query<CoolCar>) -> Query<CoolCar> {
    q.order(CoolCar::name.asc())
}
fn default_name_desc(q: Query<CoolCar>) -> Query<CoolCar> {
    q.order(CoolCar::name.desc())
}

/// `CoolCar < Car`: `default_scope { order("name desc") }` and `scope :order_using_new_style`.
#[model(table_name = "cars", default_scope = default_name_desc)]
pub struct CoolCar {
    pub id: Id<CoolCar>,
    pub name: Option<String>,
}
crate::ser_model!(CoolCar);

fn fast_name_desc(q: Query<FastCar>) -> Query<FastCar> {
    q.order(FastCar::name.desc())
}

/// `FastCar < Car`: `default_scope { order("name desc") }`.
#[model(table_name = "cars", default_scope = fast_name_desc)]
pub struct FastCar {
    pub id: Id<FastCar>,
    pub name: Option<String>,
}
crate::ser_model!(FastCar);

impl CoolCar {
    /// `scope :order_using_new_style, -> { order("name asc") }`.
    #[must_use]
    pub fn order_using_new_style() -> Query<Self> {
        order_new_style(Self::query())
    }
}

/// `Measurement` (`measurement.rb`): a PostgreSQL partitioned table with no single-column key.
#[model(table_name = "measurements", primary_key = none)]
pub struct Measurement {
    pub city_id: String,
    pub logdate: Date,
    pub peaktemp: Option<i32>,
    pub unitsales: Option<i32>,
}
crate::ser_model!(Measurement);
