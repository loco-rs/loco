//! Attrtypes (D1909): custom attribute types, the way Rails' `attribute :x, :registered_type` works.
//! Rails registers a type under a name; here the type is a Rust type implementing `AttributeType`.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::types::{Attr, AttributeInput, AttributeType, IntegerAttr};

pub struct CreateAttrtypes;

impl Change for CreateAttrtypes {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.big_integer("price").default(0);
            t.text("tags");
            t.double("weight").null();
            t.string("code").limit(20);
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_attrtypes", CreateAttrtypes),
    )
    .up()
    .await
    .expect("migrate");
}

/// `class CentsType < ActiveRecord::Type::Value`: "12.34" casts to 1234.
pub struct CentsAttr;

impl AttributeType for CentsAttr {
    type Value = i64;
    type Db = i64;

    fn cast(input: AttributeInput) -> Result<Option<i64>> {
        Ok(match input {
            AttributeInput::Nil => None,
            AttributeInput::Int(n) => Some(n),
            AttributeInput::Text(s) => {
                let d: rust_decimal::Decimal = s
                    .trim()
                    .parse()
                    .map_err(|_| Error::Configuration(format!("`{s}` is not an amount")))?;
                use rust_decimal::prelude::ToPrimitive;
                (d * rust_decimal::Decimal::from(100)).round().to_i64()
            }
            other => return Err(Error::Configuration(format!("cannot cast {other:?}"))),
        })
    }
    fn deserialize(db: i64) -> i64 {
        db
    }
    fn serialize(value: &i64) -> i64 {
        *value
    }
}

/// A comma-separated list in a text column: cast splits text, serialize joins.
pub struct CsvAttr;

impl AttributeType for CsvAttr {
    type Value = Vec<String>;
    type Db = String;

    fn cast(input: AttributeInput) -> Result<Option<Vec<String>>> {
        Ok(match input {
            AttributeInput::Nil => None,
            AttributeInput::Text(s) => Some(split(&s)),
            _ => None,
        })
    }
    fn deserialize(db: String) -> Vec<String> {
        split(&db)
    }
    fn serialize(value: &Vec<String>) -> String {
        value.join(",")
    }
}

fn split(s: &str) -> Vec<String> {
    if s.is_empty() {
        Vec::new()
    } else {
        s.split(',').map(str::to_owned).collect()
    }
}

/// A text type that is blind to case: `changed?` compares downcased values.
pub struct CaselessAttr;

impl AttributeType for CaselessAttr {
    type Value = String;
    type Db = String;

    fn cast(input: AttributeInput) -> Result<Option<String>> {
        Ok(match input {
            AttributeInput::Nil => None,
            AttributeInput::Text(s) => Some(s),
            _ => None,
        })
    }
    fn deserialize(db: String) -> String {
        db
    }
    fn serialize(value: &String) -> String {
        value.clone()
    }
    fn changed(old: &String, new: &String) -> bool {
        old.to_lowercase() != new.to_lowercase()
    }
}

fn zero_cents() -> Attr<CentsAttr> {
    Attr(0)
}

fn default_note() -> String {
    "n".to_owned()
}

fn no_tags() -> Attr<CsvAttr> {
    Attr(Vec::new())
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    #[column(initial = zero_cents)]
    pub price: Attr<CentsAttr>,
    #[column(initial = no_tags)]
    pub tags: Attr<CsvAttr>,
    /// `attribute :weight, :integer` over a float column.
    pub weight: Option<Attr<IntegerAttr<f64>>>,
    pub code: Attr<CaselessAttr>,
    /// `attribute :note, :string, default: "n"`: no column.
    #[transient]
    #[column(initial = default_note)]
    pub note: String,
}
