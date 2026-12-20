//! Unit AT (D254): attribute predicates (`present`, `predicate`) and `composed_of` assignment
//! (`compose`, `compose_none`, `compose_from`, `compose_from_nil`, `composed`). Behaviour runs on
//! SQLite always and on PostgreSQL when `ORM_PG_URL` is set. `docs/guide/querying.md` §141.

#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines
)]

use super::common;

use std::sync::atomic::{AtomicBool, Ordering};

use chrono::NaiveDate;
use loco_orm::prelude::*;
use loco_orm::sql;
use loco_orm::{
    raw, Attribute, Composed, ComposedNil, ComposedWrite, Convert, ConvertNil, Dialect, Part,
};

/// `Item`: one column of each kind a predicate answers differently.
#[model(table_name = "at_items")]
pub struct Item {
    pub id: Id<Item>,
    pub title: Option<String>,
    pub qty: Option<i32>,
    pub ratio: Option<f64>,
    pub active: Option<bool>,
    pub born: Option<Date>,
    pub at: Option<NaiveDateTime>,
    pub doc: Option<serde_json::Value>,
}

/// `Customer` with the aggregates below.
#[model(table_name = "at_customers")]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: Option<String>,
    pub balance: Option<i32>,
    pub address_street: Option<String>,
    pub address_city: Option<String>,
    pub address_country: Option<String>,
    pub gps_location: Option<String>,
}

/// `composed_of :address, mapping: [..], allow_nil: true`.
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
    fn aggregate() -> loco_orm::AggregateInfo {
        loco_orm::AggregateInfo::new::<Customer, Self>("address")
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

/// `composed_of :balance, class_name: "Money", mapping: %i(balance amount)`: nil is refused.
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
    fn aggregate() -> loco_orm::AggregateInfo {
        loco_orm::AggregateInfo::new::<Customer, Self>("balance").map(Customer::balance, "amount")
    }
}

impl ComposedWrite<Customer> for Money {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![Part::new(Customer::balance, self.amount)]
    }
}

/// `composed_of :gps_location, allow_nil: true, converter: ..` (a blank string is nil).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gps {
    pub gps_location: String,
}

/// Rails `Customer.gps_conversion_was_run`.
static GPS_CONVERTER_RAN: AtomicBool = AtomicBool::new(false);

impl Composed<Customer> for Gps {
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
    fn aggregate() -> loco_orm::AggregateInfo {
        loco_orm::AggregateInfo::new::<Customer, Self>("gps_location")
            .map(Customer::gps_location, "gps_location")
            .allow_nil()
    }
}

impl ComposedWrite<Customer> for Gps {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![Part::new(Customer::gps_location, self.gps_location.clone())]
    }
}

impl ComposedNil<Customer> for Gps {
    fn nil() -> Vec<Part<Customer>> {
        vec![Part::null(Customer::gps_location)]
    }
}

impl ConvertNil<Customer, &str> for Gps {
    fn convert(input: &str) -> Option<Self> {
        GPS_CONVERTER_RAN.store(true, Ordering::SeqCst);
        (!input.is_empty()).then(|| Self {
            gps_location: input.to_owned(),
        })
    }
}

/// `composed_of :fullname, mapping: %w(name to_s), converter:` over a string or a hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fullname {
    pub first: String,
    pub last: String,
}

/// The Ruby hash `{ first:, last: }`.
pub struct NameParts {
    pub first: &'static str,
    pub last: &'static str,
}

impl Fullname {
    fn to_s(&self) -> String {
        format!("{} {}", self.first, self.last.to_uppercase())
    }
}

impl Composed<Customer> for Fullname {
    fn matches(&self) -> Cond<Customer> {
        Customer::name.eq(self.to_s())
    }
    fn blank() -> Cond<Customer> {
        Customer::name.is_null()
    }
    fn compose(row: &Customer) -> Option<Self> {
        let name = row.name.clone()?;
        let mut parts = name.split(' ');
        Some(Self {
            first: parts.next().unwrap_or_default().to_owned(),
            last: parts.next().unwrap_or_default().to_owned(),
        })
    }
    fn aggregate() -> loco_orm::AggregateInfo {
        loco_orm::AggregateInfo::new::<Customer, Self>("fullname").map(Customer::name, "to_s")
    }
}

impl ComposedWrite<Customer> for Fullname {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![Part::new(Customer::name, self.to_s())]
    }
}

impl Convert<Customer, &str> for Fullname {
    fn convert(input: &str) -> Self {
        let (first, last) = input.split_once(' ').unwrap_or((input, ""));
        Self {
            first: first.to_owned(),
            last: last.to_owned(),
        }
    }
}

impl Convert<Customer, NameParts> for Fullname {
    fn convert(input: NameParts) -> Self {
        Self {
            first: input.first.to_owned(),
            last: input.last.to_owned(),
        }
    }
}

fn ddl(dialect: Dialect) -> Vec<&'static str> {
    match dialect {
        Dialect::Sqlite => vec![
            "CREATE TABLE at_items (id INTEGER PRIMARY KEY AUTOINCREMENT, title TEXT, qty INTEGER, ratio REAL, active BOOLEAN, born DATE, at DATETIME, doc JSON)",
            "CREATE TABLE at_customers (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT, balance INTEGER, address_street TEXT, address_city TEXT, address_country TEXT, gps_location TEXT)",
        ],
        Dialect::Postgres => vec![
            "CREATE TABLE at_items (id bigserial PRIMARY KEY, title text, qty integer, ratio double precision, active boolean, born date, at timestamp, doc jsonb)",
            "CREATE TABLE at_customers (id bigserial PRIMARY KEY, name text, balance integer, address_street text, address_city text, address_country text, gps_location text)",
        ],
        _ => vec![],
    }
}

async fn databases(name: &str) -> Vec<Db> {
    let mut out = Vec::new();
    for db in common::dbs(name).await {
        for statement in ddl(db.dialect()) {
            raw::execute(statement).run().on(&db).await.unwrap();
        }
        out.push(db);
    }
    out
}

fn elm() -> Address {
    Address {
        street: "Elm Street".into(),
        city: "Springfield".into(),
        country: "USA".into(),
    }
}

async fn customer(db: &Db) -> Customer {
    Customer::new()
        .set(Customer::name, Some("Barney Gumble".to_owned()))
        .set(Customer::balance, Some(50))
        .set(Customer::address_street, Some("Quiet Road".to_owned()))
        .set(Customer::address_city, Some("Peaceful Town".to_owned()))
        .set(Customer::address_country, Some("Tranquil Land".to_owned()))
        .set(Customer::gps_location, Some("35x-105".to_owned()))
        .create()
        .on(db)
        .await
        .unwrap()
}

// ---- attribute predicates -------------------------------------------------------------

#[tokio::test]
async fn guide_present_on_a_create_shape() {
    let shape = Item::new()
        .set(Item::title, "hello there!".to_owned())
        .set(
            Item::at,
            NaiveDate::from_ymd_opt(2020, 1, 2)
                .unwrap()
                .and_hms_opt(3, 4, 5)
                .unwrap(),
        )
        .set(Item::qty, 0);
    assert!(shape.present(Item::title));
    assert!(shape.present(Item::at));
    assert!(shape.present(Item::qty), "0 is present");
    assert!(!shape.present(Item::doc));
    let blank = Item::new().set(Item::title, String::new());
    assert!(
        !blank.present(Item::title),
        "an empty string is not present"
    );
    let spaces = Item::new().set(Item::title, "  ".to_owned());
    assert!(
        spaces.present(Item::title),
        "attribute_present? does not strip"
    );
    assert!(!spaces.predicate(Item::title), "title? does");
}

#[tokio::test]
async fn guide_present_with_booleans_and_after_a_round_trip() {
    for db in databases("at_bool").await {
        assert!(Item::new().set(Item::active, false).present(Item::active));
        assert!(Item::new().set(Item::active, true).present(Item::active));
        assert!(!Item::new().present(Item::active));
        let stored = Item::new()
            .set(Item::active, false)
            .create()
            .on(&db)
            .await
            .unwrap();
        let found = Item::find(stored.id).on(&db).await.unwrap();
        assert!(found.present(Item::active));
        assert!(
            !found.predicate(Item::active),
            "false is present but not true"
        );
        assert!(!found.present(Item::title));
    }
}

#[tokio::test]
async fn guide_predicates_by_type() {
    for db in databases("at_types").await {
        let strings = [
            (None, false),
            (Some(""), false),
            (Some(" "), false),
            (Some("Name"), true),
            (Some("false"), true),
            (Some("0"), true),
        ];
        for (value, expected) in strings {
            let row = Item::new()
                .set(Item::title, value.map(str::to_owned))
                .create()
                .on(&db)
                .await
                .unwrap();
            let row = Item::find(row.id).on(&db).await.unwrap();
            assert_eq!(row.predicate(Item::title), expected, "{value:?}");
        }
        let numbers: [(Option<i32>, bool); 4] = [
            (None, false),
            (Some(0), false),
            (Some(1), true),
            (Some(-3), true),
        ];
        for (value, expected) in numbers {
            let shape = value.map_or_else(Item::new, |n| Item::new().set(Item::qty, n));
            let row = shape.create().on(&db).await.unwrap();
            let row = Item::find(row.id).on(&db).await.unwrap();
            assert_eq!(row.predicate(Item::qty), expected, "{value:?}");
        }
        let floats = Item::new()
            .set(Item::ratio, 0.0)
            .create()
            .on(&db)
            .await
            .unwrap();
        assert!(!Item::find(floats.id)
            .on(&db)
            .await
            .unwrap()
            .predicate(Item::ratio));
        let moments = Item::new()
            .set(Item::born, NaiveDate::from_ymd_opt(2020, 1, 2).unwrap())
            .set(
                Item::at,
                NaiveDate::from_ymd_opt(2020, 1, 2)
                    .unwrap()
                    .and_hms_opt(3, 4, 5)
                    .unwrap(),
            )
            .create()
            .on(&db)
            .await
            .unwrap();
        let moments = Item::find(moments.id).on(&db).await.unwrap();
        assert!(moments.predicate(Item::born));
        assert!(moments.predicate(Item::at));
        let docs = [
            (serde_json::json!({"key": "value"}), true),
            (serde_json::json!({}), false),
            (serde_json::json!([]), false),
            (serde_json::json!([1]), true),
        ];
        for (value, expected) in docs {
            let row = Item::new()
                .set(Item::doc, value.clone())
                .create()
                .on(&db)
                .await
                .unwrap();
            let row = Item::find(row.id).on(&db).await.unwrap();
            assert_eq!(row.predicate(Item::doc), expected, "{value}");
            assert_eq!(row.present(Item::doc), expected, "{value}");
        }
    }
}

#[tokio::test]
async fn guide_predicate_of_a_computed_column() {
    for db in databases("at_computed").await {
        Item::new()
            .set(Item::title, "Budget".to_owned())
            .create()
            .on(&db)
            .await
            .unwrap();
        let rows = Item::query()
            .select((
                Item::id,
                sql::val(1).eq(sql::val(2)),
                sql::val(2).eq(sql::val(2)),
            ))
            .all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert!(!rows[0].1.predicate());
        assert!(rows[0].2.predicate());
    }
}

#[test]
fn values_answer_without_a_model() {
    assert!(!String::new().present());
    assert!(" ".to_owned().present());
    assert!(!" ".to_owned().predicate());
    assert!(0_i32.present());
    assert!(!0_i32.predicate());
    assert!(!None::<bool>.present());
    assert!(Some(false).present());
    assert!(!Some(false).predicate());
}

// ---- composed_of assignment -----------------------------------------------------------

#[tokio::test]
async fn guide_compose_writes_every_mapped_column() {
    for db in databases("at_compose").await {
        let row = customer(&db).await;
        let change = row.clone().change().compose(&elm());
        assert_eq!(change.composed::<Address>(), Some(elm()));
        assert_eq!(
            change.attribute(Customer::address_city),
            Some("Springfield".to_owned())
        );
        let saved = change.update().on(&db).await.unwrap();
        assert_eq!(Address::compose(&saved), Some(elm()));
        let found = Customer::find(row.id).on(&db).await.unwrap();
        assert_eq!(Address::compose(&found), Some(elm()));
        let found = found
            .change()
            .compose(&Money { amount: 100 })
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(
            Customer::find(row.id).on(&db).await.unwrap().balance,
            Some(100)
        );
        assert_eq!(found.balance, Some(100));
    }
}

#[tokio::test]
async fn guide_compose_none_writes_null() {
    for db in databases("at_compose_none").await {
        let row = customer(&db).await;
        let change = row.clone().change().compose_none::<Address>();
        assert_eq!(change.composed::<Address>(), None);
        assert_eq!(change.attribute(Customer::address_street), None);
        assert_eq!(change.attribute(Customer::address_country), None);
        change.update().on(&db).await.unwrap();
        let found = Customer::find(row.id).on(&db).await.unwrap();
        assert_eq!(Address::compose(&found), None);
        assert_eq!(found.address_city, None);
        assert_eq!(found.gps_location.as_deref(), Some("35x-105"));
    }
}

#[tokio::test]
async fn guide_compose_from_runs_the_converter() {
    for db in databases("at_convert").await {
        let row = customer(&db).await;
        let change = row
            .clone()
            .change()
            .compose_from::<Fullname, _>("Barnoit Gumbleau");
        assert_eq!(
            change.composed::<Fullname>().map(|n| n.to_s()),
            Some("Barnoit GUMBLEAU".to_owned())
        );
        change.update().on(&db).await.unwrap();
        let found = Customer::find(row.id).on(&db).await.unwrap();
        assert_eq!(found.name.as_deref(), Some("Barnoit GUMBLEAU"));
        let found = found
            .change()
            .compose_from::<Fullname, _>(NameParts {
                first: "Barney",
                last: "Stinson",
            })
            .update()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(found.name.as_deref(), Some("Barney STINSON"));
    }
}

#[tokio::test]
async fn guide_a_converter_may_answer_nil_and_nil_runs_none() {
    for db in databases("at_convert_nil").await {
        let row = customer(&db).await;
        GPS_CONVERTER_RAN.store(false, Ordering::SeqCst);
        let change = row.clone().change().compose_none::<Gps>();
        assert!(
            !GPS_CONVERTER_RAN.load(Ordering::SeqCst),
            "nil runs no converter"
        );
        assert_eq!(change.composed::<Gps>(), None);
        let moved = row.clone().change().compose_from_nil::<Gps, _>("39x111");
        assert!(GPS_CONVERTER_RAN.load(Ordering::SeqCst));
        assert_eq!(
            moved.composed::<Gps>().map(|g| g.gps_location),
            Some("39x111".to_owned())
        );
        row.clone()
            .change()
            .compose_from_nil::<Gps, _>("")
            .update()
            .on(&db)
            .await
            .unwrap();
        let found = Customer::find(row.id).on(&db).await.unwrap();
        assert_eq!(found.gps_location, None);
    }
}

#[tokio::test]
async fn compose_in_update_all() {
    for db in databases("at_compose_all").await {
        let row = customer(&db).await;
        let n = Customer::query()
            .all_rows()
            .change()
            .compose(&elm())
            .update_all()
            .on(&db)
            .await
            .unwrap();
        assert_eq!(n, 1);
        assert_eq!(
            Address::compose(&Customer::find(row.id).on(&db).await.unwrap()),
            Some(elm())
        );
    }
}

#[test]
fn a_part_names_columns_of_its_own_model() {
    let part = Part::<Customer>::new(Customer::balance, 5);
    #[allow(
        clippy::redundant_clone,
        reason = "the test asserts that a Part is Clone"
    )]
    let _ = part.clone();
}
