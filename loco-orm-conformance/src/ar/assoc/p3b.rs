//! Unit P3 (D177): `Topic` with its `Reply` children as `persistence_test.rb` builds them
//! (`has_many :replies, dependent: :destroy`), over the full `topics` column list so a
//! whole-record check serializes like the Rails record.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Topic`: `has_many :replies, foreign_key: "parent_id", dependent: :destroy`.
#[model(table_name = "topics")]
#[has_many(replies: Reply, foreign_key = parent_id, dependent = delete)]
pub struct Topic {
    pub id: Id<Topic>,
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
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Topic);

/// `Reply < Topic`: the same table, a child of a topic through `parent_id`.
#[model(table_name = "topics")]
#[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
pub struct Reply {
    pub id: Id<Reply>,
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
    pub parent_id: Option<Id<Topic>>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(name = "group")]
    pub group_: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Reply);

/// `Topic` with `updated_at` managed: a write moves it to the clock unless the changeset
/// names it (`record_timestamps`, `update_columns(.., touch: true)`).
#[model(table_name = "topics")]
pub struct StampedTopic {
    pub id: Id<StampedTopic>,
    pub title: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(StampedTopic);

/// `Developer`: `updated_at` is `legacy_updated_at` (`alias_attribute`), managed.
#[model(table_name = "developers")]
pub struct StampedDeveloper {
    pub id: Id<StampedDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(StampedDeveloper);

/// `Parrot` with its update stamp managed (the row is created through the unmanaged
/// `models::Parrot`, which takes both instants).
#[model(table_name = "parrots")]
pub struct StampedParrot {
    pub id: Id<StampedParrot>,
    pub name: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(StampedParrot);
