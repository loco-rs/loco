//! Unit XG: the virtual attributes of `dirty_test.rb` (`attribute :non_persisted_attribute, :string` on
//! `people`, `attribute :field, :string` on `pirates`): a `#[transient]` field is such an attribute, listed by
//! `attribute_names()` and stored nowhere.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Class.new(ActiveRecord::Base) { self.table_name = "people"; attribute :non_persisted_attribute, :string }`.
#[model(table_name = "people")]
pub struct VirtualPerson {
    pub id: Id<VirtualPerson>,
    pub first_name: String,
    #[column(max_len = 1)]
    pub gender: Option<String>,
    #[lock_version]
    pub lock_version: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
    #[transient]
    pub non_persisted_attribute: Option<String>,
}

/// `Class.new(ActiveRecord::Base) { self.table_name = "pirates"; attribute :field, :string }`.
#[model(table_name = "pirates")]
pub struct FieldPirate {
    pub id: Id<FieldPirate>,
    pub catchphrase: Option<String>,
    pub parrot_id: Option<i32>,
    pub non_validated_parrot_id: Option<i32>,
    pub created_on: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
    #[transient]
    pub field: Option<String>,
}

pub mod round_trip {
    use loco_orm::prelude::*;

    #[must_use]
    pub fn default_email() -> String {
        "test@test.com".to_owned()
    }
    #[must_use]
    pub const fn default_approved() -> bool {
        true
    }
    #[must_use]
    pub const fn default_replies_count() -> i32 {
        0
    }

    /// `Topic` with serde derives, for `yaml_serialization_test.rb`: a record dumped to YAML and loaded back.
    #[derive(serde::Serialize, serde::Deserialize)]
    #[model(table_name = "topics", wire)]
    pub struct Topic {
        pub id: Id<Topic>,
        #[column(max_len = 250)]
        pub title: Option<String>,
        pub author_name: Option<String>,
        #[column(default, initial = default_email)]
        pub author_email_address: Option<String>,
        pub written_on: Option<NaiveDateTime>,
        pub bonus_time: Option<Time>,
        pub last_read: Option<Date>,
        pub content: Coded<Yaml<String>>,
        pub important: Option<String>,
        pub binary_content: Option<Vec<u8>>,
        #[column(default, initial = default_approved)]
        pub approved: Option<bool>,
        #[column(default, initial = default_replies_count)]
        pub replies_count: Option<i32>,
        #[column(default, initial = default_replies_count)]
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
}

/// `Topic` whose `content` is a serialized Hash (`serialize :content`), over the columns the row reads.
#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "topics")]
pub struct RoundTripContentTopic {
    pub id: Id<RoundTripContentTopic>,
    pub title: Option<String>,
    pub content: Coded<Yaml<serde_json::Value>>,
}

/// `serialize :content, type: Array` (`YAMLColumn.new("tags", Array)`): a list of strings.
#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "topics")]
pub struct TagsTopic {
    pub id: Id<TagsTopic>,
    pub content: Coded<Yaml<Vec<String>>>,
}

/// `Binary` (`binaries`), rebuilt from its wire formats.
#[model(table_name = "binaries", wire)]
pub struct WireBinary {
    pub id: Id<WireBinary>,
    pub name: Option<String>,
    pub data: Option<Vec<u8>>,
    pub short_data: Option<Vec<u8>>,
    pub blob_data: Option<Vec<u8>>,
}

/// `serialize :payload, coder: JSON` over the `json` column of `json_data_type`.
#[model(table_name = "json_data_type")]
pub struct CodedJsonPayload {
    pub id: Id<CodedJsonPayload>,
    #[column(default)]
    pub payload: Option<Coded<loco_orm::JsonText>>,
}

/// `serialize :tags, type: Array` over the `character varying[]` column of `pg_array_tags`.
#[model(table_name = "pg_array_tags")]
pub struct CodedArrayTags {
    pub id: Id<CodedArrayTags>,
    pub tags: Option<Coded<Yaml<Vec<String>>>>,
}

/// `model.serialize :group, coder: JSON` on `topics.group`.
#[model(table_name = "topics")]
pub struct GroupTopic {
    pub id: Id<GroupTopic>,
    #[column(name = "group")]
    pub group_: Option<Coded<Yaml<serde_json::Value>>>,
}

/// `Post` with `alias_attribute :text, :body` (`post.rb`): `Post.arel_table[:text]` is the `body` attribute.
#[model(table_name = "posts", alias_attribute(text = "body"))]
pub struct AliasPost {
    pub id: Id<AliasPost>,
    pub body: String,
}
