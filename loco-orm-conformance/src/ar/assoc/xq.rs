//! Unit XQ (D3601): models of the `core_test.rb` inspect rows.
//!
//! - `TitlePrimaryKeyTopic` (`topic.rb`: `self.primary_key = :title`): the `topics` row keyed by
//!   its title, read from a `Topic` with `becomes`.
//! - `shouting::Topic`: Rails' `topic.instance_eval { def attribute_for_inspect(name) .. }`, an
//!   override of one record's `attribute_for_inspect`. A Rust record has no singleton methods, so
//!   the override is the model's `impl Inspect` (`#[model(inspect)]`).
//! - `inspecting::Topic`: `Class.new(Topic) { def inspect = "inspecting topic" }`.
//! - `NonExistentTable`: a model whose table the schema does not have.
#![allow(missing_docs)]

use crate::ar::assoc::t3::WhichTopic;
use crate::ar::assoc::xg::round_trip::{default_approved, default_email, default_replies_count};
use loco_orm::prelude::*;
use loco_orm::{ColumnRef, Inspect};

/// `TitlePrimaryKeyTopic < Topic` (`self.primary_key = :title`).
#[model(table_name = "topics", sti(column = type_))]
pub struct TitlePrimaryKeyTopic {
    /// The `id` column, an ordinary attribute here (the key is `title`).
    #[column(name = "id")]
    pub topic_id: i64,
    #[primary_key]
    #[column(max_len = 250)]
    pub title: String,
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
    pub parent_id: Option<i64>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<WhichTopic>,
    #[column(name = "group")]
    pub group_: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}

macro_rules! topic {
    (content: [$($content:tt)*] $(, $($opt:tt)*)?) => {
        #[model(table_name = "topics" $(, $($opt)*)?)]
        pub struct Topic {
            pub id: Id<Topic>,
            #[column(max_len = 250)]
            pub title: Option<String>,
            pub author_name: Option<String>,
            pub author_email_address: Option<String>,
            pub written_on: Option<NaiveDateTime>,
            pub bonus_time: Option<Time>,
            pub last_read: Option<Date>,
            pub content: $($content)*,
            pub important: Option<String>,
            pub binary_content: Option<Vec<u8>>,
            #[column(default)]
            pub approved: Option<bool>,
            #[column(default)]
            pub replies_count: Option<i32>,
            #[column(default)]
            pub unique_replies_count: Option<i32>,
            pub parent_id: Option<i64>,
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
    };
}

/// `def attribute_for_inspect(name) = name == "title" ? title.upcase.inspect : super`.
pub mod shouting {
    use super::*;

    topic!(content: [Option<String>], inspect);

    impl Inspect for Topic {
        fn inspect_attribute(&self, column: ColumnRef<Self>, shown: String) -> String {
            if column.is(Self::title) {
                loco_orm::inspect::string(&self.title.clone().unwrap_or_default().to_uppercase())
            } else {
                shown
            }
        }
    }
}

/// `Class.new(Topic) { def inspect = "inspecting topic" }`.
pub mod inspecting {
    use super::*;

    topic!(content: [Option<String>], inspect);

    impl Inspect for Topic {
        fn inspect_override(&self) -> Option<String> {
            Some("inspecting topic".to_owned())
        }
    }
}

/// `Topic` with its `serialize :content`: the inspected `content` is the decoded value.
pub mod decoded {
    use super::*;

    topic!(content: [Coded<Yaml<serde_json::Value>>]);
}

/// `class NonExistentTable < ActiveRecord::Base; end`: no such table.
#[model(table_name = "non_existent_tables")]
pub struct NonExistentTable {
    pub id: Id<NonExistentTable>,
}

use crate::ar::assoc::t3::{
    ConditionalStiPost, Post, SpecialPost, StiPost, SubAbstractStiPost, SubConditionalStiPost,
    SubStiPost, WhichPost,
};

/// A `posts` row as its own class (Rails instantiates each row's `type`), for the relation
/// inspect rows of `relations_test.rb`: `#<SpecialPost id: 2, ..>`.
#[sti_enum(base = Post, kind = WhichPost, column = type_)]
pub enum AnyPost {
    #[base]
    Untyped(Post),
    Post(Post),
    SpecialPost(SpecialPost),
    StiPost(StiPost),
    SubStiPost(SubStiPost),
    SubAbstractStiPost(SubAbstractStiPost),
    ConditionalStiPost(ConditionalStiPost),
    SubConditionalStiPost(SubConditionalStiPost),
}

/// `Topic` with its `serialize :content` (YAML) and `alias_attribute :heading, :title`
/// (`topic.rb`), for the `attribute_for_inspect` rows: the inspected `content` is the decoded
/// value (`["some_value"]`), not the YAML text.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "topics", alias_attribute(heading = "title"))]
pub struct YamlTopic {
    pub id: Id<YamlTopic>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    #[column(default, initial = default_email)]
    pub author_email_address: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    pub bonus_time: Option<Time>,
    pub last_read: Option<Date>,
    pub content: Coded<Yaml<serde_json::Value>>,
    pub important: Option<String>,
    pub binary_content: Option<Vec<u8>>,
    #[column(default, initial = default_approved)]
    pub approved: Option<bool>,
    #[column(default, initial = default_replies_count)]
    pub replies_count: Option<i32>,
    #[column(default, initial = default_replies_count)]
    pub unique_replies_count: Option<i32>,
    pub parent_id: Option<i64>,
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

/// `NonPrimaryKey` (`non_primary_key.rb`): `non_primary_keys` has an `id` column that is not a key.
#[model(table_name = "non_primary_keys", primary_key = none)]
pub struct NonPrimaryKey {
    pub id: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
}

/// `Topic` with a `#[transient]` attribute, for `select("1 as virtual_field")` read as records.
pub mod virtual_field {
    use loco_orm::prelude::*;

    #[model(table_name = "topics")]
    pub struct Topic {
        pub id: Id<Topic>,
        pub title: Option<String>,
        #[transient]
        pub virtual_field: Option<i64>,
    }
}
