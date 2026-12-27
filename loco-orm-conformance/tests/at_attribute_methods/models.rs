//! Models of this binary: `topic.rb` with `alias_attribute :heading, :title`, the two
//! `ToBeLoadedFirst` / `ToBeLoadedSecond` classes of `attribute_methods_test.rb:1405`, and the
//! composite-key `Cpk::Order`.
#![allow(dead_code, non_upper_case_globals)]

use loco_orm::prelude::*;
use loco_orm_conformance::ser_model;

/// `Topic` over the whole `topics` row, `content` as the text it is; `DocTopic` has `serialize :content`.
/// `alias_attribute :heading, :title` and the `id_value` alias Rails adds for an `id` column.
#[model(table_name = "topics")]
pub struct AtTopic {
    pub id: Id<AtTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub author_email_address: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    pub bonus_time: Option<Time>,
    pub last_read: Option<Date>,
    pub content: Option<String>,
    pub important: Option<String>,
    pub binary_content: Option<Vec<u8>>,
    #[column(default)]
    pub approved: Option<bool>,
    #[column(default)]
    pub replies_count: Option<i32>,
    #[column(default)]
    pub unique_replies_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(name = "group")]
    pub group_: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
ser_model!(AtTopic);

impl AtTopic {
    /// `alias_attribute :heading, :title` (`topic.rb`).
    pub const heading: at_topic::title = at_topic::title;
    /// The `id_value` alias Active Record defines for a table with an `id` column.
    pub const id_value: at_topic::id = at_topic::id;
}

/// `ToBeLoadedFirst`: `alias_attribute :subject, :author_name`.
#[model(table_name = "topics")]
pub struct ToBeLoadedFirst {
    pub id: Id<ToBeLoadedFirst>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

impl ToBeLoadedFirst {
    pub const subject: to_be_loaded_first::author_name = to_be_loaded_first::author_name;
}

/// `ToBeLoadedSecond`: `alias_attribute :subject, :title`, the same name for another column.
#[model(table_name = "topics")]
pub struct ToBeLoadedSecond {
    pub id: Id<ToBeLoadedSecond>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

impl ToBeLoadedSecond {
    pub const subject: to_be_loaded_second::title = to_be_loaded_second::title;
}

/// `Cpk::Order`: keyed by `(shop_id, id)`; Rails' `id_value` reads the `id` column.
#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
pub struct AtCpkOrder {
    pub shop_id: i32,
    pub id: i64,
    pub status: Option<String>,
    #[column(default)]
    pub books_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}

impl AtCpkOrder {
    /// `alias_attribute :id_value, :id` of a composite-key model.
    pub const id_value: at_cpk_order::id = at_cpk_order::id;
}

/// `Topic` whose `content` is `serialize :content, coder: YAML` over an array: the same `topics`
/// row as `AtTopic`, with the column read and written through a YAML-list `Codec`.
pub struct YamlList;

impl loco_orm::coded::Codec for YamlList {
    type Value = Vec<String>;
    #[allow(
        clippy::format_push_string,
        reason = "a one-off test string; test code"
    )]
    fn dump(value: &Self::Value) -> Option<String> {
        let mut out = String::from("---\n");
        for item in value {
            out.push_str(&format!("- {item}\n"));
        }
        Some(out)
    }
    fn load(text: Option<&str>) -> Result<Self::Value, String> {
        Ok(text
            .map(|t| {
                t.lines()
                    .filter_map(|l| l.strip_prefix("- "))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default())
    }
}

#[model(table_name = "topics")]
pub struct YamlTopic {
    pub id: Id<YamlTopic>,
    pub content: Option<loco_orm::coded::Coded<YamlList>>,
}

/// `Topic` with `serialize :content`: any document, in the YAML Rails writes.
#[model(table_name = "topics")]
pub struct DocTopic {
    pub id: Id<DocTopic>,
    pub title: Option<String>,
    pub content: Option<loco_orm::coded::Coded<loco_orm::coded::Yaml<serde_json::Value>>>,
}

/// `class EpochTimestamp < ActiveRecord::Type::DateTime` (`deserialize` is `Time.at(int).utc`,
/// `serialize` is `time.to_i`) over a `bigint` column.
pub struct EpochTimestamp;

impl loco_orm::types::AttributeType for EpochTimestamp {
    type Value = NaiveDateTime;
    type Db = i64;
    fn cast(input: loco_orm::types::AttributeInput) -> Result<Option<NaiveDateTime>> {
        use loco_orm::types::AttributeInput;
        Ok(match input {
            AttributeInput::Time(t) => Some(t),
            AttributeInput::Int(secs) => {
                chrono::DateTime::from_timestamp(secs, 0).map(|t| t.naive_utc())
            }
            _ => None,
        })
    }
    fn deserialize(db: i64) -> NaiveDateTime {
        chrono::DateTime::from_timestamp(db, 0)
            .map_or_else(NaiveDateTime::default, |t| t.naive_utc())
    }
    fn serialize(value: &NaiveDateTime) -> i64 {
        value.and_utc().timestamp()
    }
}

/// `model.table_name = "minimalistics"; model.attribute :expires_at, :epoch_timestamp`.
#[model(table_name = "minimalistics")]
pub struct AtEpoch {
    pub id: Id<AtEpoch>,
    pub expires_at: Option<loco_orm::types::Attr<EpochTimestamp>>,
}

/// `EpochTimestamp` of a zone-aware attribute: the same column, read in the current zone.
pub struct ZonedEpoch;

impl loco_orm::types::AttributeType for ZonedEpoch {
    type Value = loco_orm::zone::TimeWithZone;
    type Db = i64;
    fn cast(input: loco_orm::types::AttributeInput) -> Result<Option<Self::Value>> {
        Ok(EpochTimestamp::cast(input)?.map(|t| loco_orm::zone::current().show(t.and_utc())))
    }
    fn deserialize(db: i64) -> Self::Value {
        loco_orm::zone::current().show(EpochTimestamp::deserialize(db).and_utc())
    }
    fn serialize(value: &Self::Value) -> i64 {
        value.utc().timestamp()
    }
}

/// `model.attribute :expires_at, :epoch_timestamp` declared again inside `in_time_zone`.
#[model(table_name = "minimalistics")]
pub struct AtZonedEpoch {
    pub id: Id<AtZonedEpoch>,
    pub expires_at: Option<loco_orm::types::Attr<ZonedEpoch>>,
}

/// `Topic` with the attributes the predicate rows define (`attribute :user_defined_text, :text`, ..).
#[model(table_name = "topics")]
pub struct AtUserDefined {
    pub id: Id<AtUserDefined>,
    #[transient]
    pub user_defined_text:
        Option<loco_orm::types::Attr<loco_orm::types::StringAttr<{ usize::MAX }>>>,
    #[transient]
    pub user_defined_date: Option<Date>,
    #[transient]
    pub user_defined_datetime: Option<NaiveDateTime>,
    #[transient]
    pub user_defined_time: Option<Time>,
    #[transient]
    pub user_defined_json: Option<serde_json::Value>,
}
