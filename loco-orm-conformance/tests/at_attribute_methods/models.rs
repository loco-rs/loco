//! Models of this binary: `topic.rb` with `alias_attribute :heading, :title`, the two
//! `ToBeLoadedFirst` / `ToBeLoadedSecond` classes of `attribute_methods_test.rb:1405`, and the
//! composite-key `Cpk::Order`.
#![allow(dead_code, non_upper_case_globals)]

use loco_orm::prelude::*;
use loco_orm_conformance::ser_model;

/// `Topic` over the whole `topics` row. `content` is `serialize :content`: the column holds the
/// document as text, which the port writes and reads itself (the `JsonBook` precedent).
/// `alias_attribute :heading, :title` and the `id_value` alias Rails adds for an `id` column.
#[model(table = "topics")]
pub struct AtTopic {
    pub id: Id<AtTopic>,
    #[column(max_len = 250)]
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
#[model(table = "topics")]
pub struct ToBeLoadedFirst {
    pub id: Id<ToBeLoadedFirst>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

impl ToBeLoadedFirst {
    pub const subject: to_be_loaded_first::author_name = to_be_loaded_first::author_name;
}

/// `ToBeLoadedSecond`: `alias_attribute :subject, :title`, the same name for another column.
#[model(table = "topics")]
pub struct ToBeLoadedSecond {
    pub id: Id<ToBeLoadedSecond>,
    pub title: Option<String>,
    pub author_name: Option<String>,
}

impl ToBeLoadedSecond {
    pub const subject: to_be_loaded_second::title = to_be_loaded_second::title;
}

/// `Cpk::Order`: keyed by `(shop_id, id)`; Rails' `id_value` reads the `id` column.
#[model(table = "cpk_orders", key = (shop_id, id))]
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

#[model(table = "topics")]
pub struct YamlTopic {
    pub id: Id<YamlTopic>,
    pub content: Option<loco_orm::coded::Coded<YamlList>>,
}
