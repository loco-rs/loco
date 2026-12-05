//! Unit T3: single-table inheritance families the deferred `sti` rows need (D126).
//!
//! `topics` (`Topic`, `Reply`, `SillyReply`), `companies` with associations over its subtypes,
//! `posts` (`Post`, `SpecialPost`, `StiPost`) and the `people`/`memberships` hierarchy. Each
//! family follows T2 (D116): a `#[db_enum]` of class names, a base model with an optional
//! discriminator, one model per subtype and a closed `#[sti_enum]`.
#![allow(missing_docs)]

use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::{json, Value};

// ---- topics ----------------------------------------------------------------------------------

#[db_enum]
pub enum TopicKind {
    #[stored("Reply")]
    Reply,
}

/// `Topic`: the base class; `type` is NULL for a plain topic.
#[model(table = "topics", sti(column = type_))]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub content: Option<String>,
    #[column(default)]
    pub approved: Option<bool>,
    #[column(default)]
    pub replies_count: Option<i32>,
    pub parent_id: Option<i32>,
    #[column(name = "type")]
    pub type_: Option<TopicKind>,
}
crate::ser_model!(Topic);

/// `Reply < Topic`.
#[model(table = "topics", sti(column = type_, kinds = [TopicKind::Reply]))]
pub struct Reply {
    pub id: Id<Reply>,
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub content: Option<String>,
    #[column(default)]
    pub approved: Option<bool>,
    #[column(default)]
    pub replies_count: Option<i32>,
    pub parent_id: Option<i32>,
    #[column(name = "type")]
    pub type_: TopicKind,
}
crate::ser_model!(Reply);

#[sti_enum(base = Topic, kind = TopicKind, column = type_)]
pub enum AnyTopic {
    #[base]
    Topic(Topic),
    Reply(Reply),
}

impl Ser for AnyTopic {
    fn ser(&self) -> Value {
        json!({ "__class": match self.kind() {
            None => "Topic",
            Some(kind) => loco_orm::__private::DbEnum::as_db(&kind),
        } })
    }
}
