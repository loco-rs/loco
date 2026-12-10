//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use loco_orm::{AggregateInfo, Composed, ComposedNil, ComposedWrite, Convert, Part};

pub struct CreateCustomers;

impl Change for CreateCustomers {
    fn change(&self, s: &mut Schema) {
        s.create_table("customers", |t| {
            t.id();
            t.string("name").limit(20);
            t.integer("balance_cents").null();
            t.string("balance_currency").limit(3).null();
            t.string("address_street").limit(30).null();
            t.string("address_city").limit(30).null();
            t.string("location").limit(30).null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_customers", CreateCustomers),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: String,
    pub balance_cents: Option<i32>,
    pub balance_currency: Option<String>,
    pub address_street: Option<String>,
    pub address_city: Option<String>,
    pub location: Option<Attr<GpsType>>,
}

/// `Money = Data.define(:cents, :currency)`: a plain struct, immutable unless a binding is `mut`.
#[derive(Debug, Clone, PartialEq)]
pub struct Money {
    pub cents: i32,
    pub currency: String,
}

/// `composed_of :balance, mapping: .., constructor: ->(cents, currency) { Money.new(cents || 0, currency || "USD") }`
/// (no `allow_nil`: a row with NULL columns still composes).
impl Composed<Customer> for Money {
    fn matches(&self) -> Cond<Customer> {
        Cond::all_of([
            Customer::balance_cents.eq(self.cents),
            Customer::balance_currency.eq(self.currency.clone()),
        ])
    }
    fn blank() -> Cond<Customer> {
        Cond::all_of([
            Customer::balance_cents.is_null(),
            Customer::balance_currency.is_null(),
        ])
    }
    fn compose(row: &Customer) -> Option<Self> {
        Some(Self {
            cents: row.balance_cents.unwrap_or(0),
            currency: row
                .balance_currency
                .clone()
                .unwrap_or_else(|| "USD".to_owned()),
        })
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("balance")
            .map(Customer::balance_cents, "cents")
            .map(Customer::balance_currency, "currency")
    }
}
impl ComposedWrite<Customer> for Money {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![
            Part::new(Customer::balance_cents, self.cents),
            Part::new(Customer::balance_currency, self.currency.clone()),
        ]
    }
}
/// `converter: ->(value) { Money.new((value * 100).to_i, "USD") }`
impl Convert<Customer, f64> for Money {
    fn convert(value: f64) -> Self {
        Self {
            cents: (value * 100.0) as i32,
            currency: "USD".to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Address {
    pub street: Option<String>,
    pub city: Option<String>,
}

/// `composed_of :address, allow_nil: true`: nil only when every mapped column is NULL.
impl Composed<Customer> for Address {
    fn matches(&self) -> Cond<Customer> {
        let one = |c: Cond<Customer>| c;
        Cond::all_of([
            match &self.street {
                Some(s) => one(Customer::address_street.eq(s.clone())),
                None => one(Customer::address_street.is_null()),
            },
            match &self.city {
                Some(s) => one(Customer::address_city.eq(s.clone())),
                None => one(Customer::address_city.is_null()),
            },
        ])
    }
    fn blank() -> Cond<Customer> {
        Cond::all_of([
            Customer::address_street.is_null(),
            Customer::address_city.is_null(),
        ])
    }
    fn compose(row: &Customer) -> Option<Self> {
        if row.address_street.is_none() && row.address_city.is_none() {
            None
        } else {
            Some(Self {
                street: row.address_street.clone(),
                city: row.address_city.clone(),
            })
        }
    }
    fn aggregate() -> AggregateInfo {
        AggregateInfo::new::<Customer, Self>("address")
            .map(Customer::address_street, "street")
            .map(Customer::address_city, "city")
            .allow_nil()
    }
}
impl ComposedWrite<Customer> for Address {
    fn decompose(&self) -> Vec<Part<Customer>> {
        vec![
            match &self.street {
                Some(s) => Part::new(Customer::address_street, s.clone()),
                None => Part::null(Customer::address_street),
            },
            match &self.city {
                Some(s) => Part::new(Customer::address_city, s.clone()),
                None => Part::null(Customer::address_city),
            },
        ]
    }
}
impl ComposedNil<Customer> for Address {
    fn nil() -> Vec<Part<Customer>> {
        vec![
            Part::null(Customer::address_street),
            Part::null(Customer::address_city),
        ]
    }
}
/// `converter: ->(value) { Address.new(*value.split(", ", 2)) }`
impl Convert<Customer, &str> for Address {
    fn convert(value: &str) -> Self {
        let mut parts = value.splitn(2, ", ");
        Self {
            street: parts.next().map(str::to_owned),
            city: parts.next().map(str::to_owned),
        }
    }
}

/// `Gps = Data.define(:lat, :lon)` and `attribute :location, GpsType.new`.
#[derive(Debug, Clone, PartialEq)]
pub struct Gps {
    pub lat: f64,
    pub lon: f64,
}

pub struct GpsType;

impl AttributeType for GpsType {
    type Value = Gps;
    type Db = String;
    fn cast(input: AttributeInput) -> Result<Option<Gps>> {
        Ok(match input {
            AttributeInput::Text(text) => {
                let mut parts = text.split(',');
                let lat = parts
                    .next()
                    .and_then(|p| p.trim().parse().ok())
                    .unwrap_or(0.0);
                let lon = parts
                    .next()
                    .and_then(|p| p.trim().parse().ok())
                    .unwrap_or(0.0);
                Some(Gps { lat, lon })
            }
            _ => None,
        })
    }
    fn deserialize(db: String) -> Gps {
        let mut parts = db.split(',');
        Gps {
            lat: parts.next().and_then(|p| p.parse().ok()).unwrap_or(0.0),
            lon: parts.next().and_then(|p| p.parse().ok()).unwrap_or(0.0),
        }
    }
    fn serialize(value: &Gps) -> String {
        format!("{:?},{:?}", value.lat, value.lon)
    }
}
