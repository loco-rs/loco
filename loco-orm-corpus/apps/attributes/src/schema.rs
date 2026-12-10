//! Attributes (D1851): migrations and models. One table exercises the attribute API: a custom
//! money type, normalizers, a serialized list, a store, two enums and a readonly column.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::types::{Attr, AttributeInput, AttributeType};
use serde::{Deserialize, Serialize};

pub struct CreateAttributes;

impl Change for CreateAttributes {
    fn change(&self, s: &mut Schema) {
        s.create_table("products", |t| {
            t.id();
            t.string("name").limit(40);
            t.string("sku").limit(20);
            t.big_integer("price").default(0);
            t.text("tags");
            t.json("settings");
            t.enum_text("status", ["draft", "live", "retired"])
                .default("draft");
            t.integer("kind").default(0);
            t.string("code").limit(10);
            t.integer("stock").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_attributes", CreateAttributes),
    )
    .up()
    .await
    .expect("migrate");
}

/// Rails `attribute :price, :money`: a string such as `"12.34"` is cast to cents; the column holds cents.
pub struct MoneyAttr;

impl AttributeType for MoneyAttr {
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
                    .map_err(|_| Error::Configuration(format!("`{s}` is not a money amount")))?;
                use rust_decimal::prelude::ToPrimitive;
                (d * rust_decimal::Decimal::from(100)).round().to_i64()
            }
            other => {
                return Err(Error::Configuration(format!(
                    "cannot cast {other:?} to money"
                )))
            }
        })
    }

    fn deserialize(db: i64) -> i64 {
        db
    }

    fn serialize(value: &i64) -> i64 {
        *value
    }
}

/// Rails `serialize :tags, type: Array, coder: JSON` over a text column.
pub struct TagsAttr;

impl AttributeType for TagsAttr {
    type Value = Vec<String>;
    type Db = String;

    fn cast(input: AttributeInput) -> Result<Option<Vec<String>>> {
        Ok(match input {
            AttributeInput::Nil => None,
            AttributeInput::Json(v) => serde_json::from_value(v).ok(),
            AttributeInput::Text(s) => Some(vec![s]),
            _ => None,
        })
    }

    fn deserialize(db: String) -> Vec<String> {
        serde_json::from_str(&db).unwrap_or_default()
    }

    fn serialize(value: &Vec<String>) -> String {
        serde_json::to_string(value).unwrap_or_default()
    }
}

/// `store_accessor :settings, :color, :size`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
}

/// `enum :status, { draft: "draft", live: "live", retired: "retired" }, prefix: true`.
#[db_enum(text)]
pub enum Status {
    Draft,
    Live,
    Retired,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Live => "live",
            Self::Retired => "retired",
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "draft" => Some(Self::Draft),
            "live" => Some(Self::Live),
            "retired" => Some(Self::Retired),
            _ => None,
        }
    }
}

/// `enum :kind, { physical: 0, digital: 1 }, suffix: true`.
#[db_enum(int)]
pub enum Kind {
    Physical = 0,
    Digital = 1,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Physical => "physical",
            Self::Digital => "digital",
        }
    }
}

fn zero_price() -> Attr<MoneyAttr> {
    Attr(0)
}

fn squish(name: String) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn upcase(sku: String) -> String {
    sku.trim().to_uppercase()
}

#[model]
pub struct Product {
    pub id: Id<Product>,
    #[column(normalize = squish)]
    pub name: String,
    #[column(normalize = upcase)]
    pub sku: String,
    #[column(initial = zero_price)]
    pub price: Attr<MoneyAttr>,
    pub tags: Attr<TagsAttr>,
    pub settings: Json<Settings>,
    pub status: Status,
    pub kind: Kind,
    #[column(readonly)]
    pub code: String,
    #[column(default)]
    pub stock: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
