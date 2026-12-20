//! Unit XP: models for the last `fixtures_test.rb` rows (D3500). Rails' own fixture models where
//! the generated skeletons leave out what a fixture load depends on: timestamp columns Rails
//! fills (`accounts.updated_at`, `topics.created_at`), a string primary key (`subscribers.nick`),
//! a table with no key (`developers_projects`), the anonymous `ParrotTreasure` join models of
//! `HasManyThroughFixture`, the stores of `Admin::User`, the `Cpk::Post` composite-owner
//! `has_many :tags, through: :posts_tags`, and `OtherDog` (the `dogs` table of the second
//! database).
#![allow(missing_docs)]

use std::collections::BTreeMap;

use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::Value;

use super::xo::TreasureRow;

/// `Account` (`account.rb`): Rails fills `updated_at` (the table has no `created_at`).
#[model(table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub credit_limit: Option<i32>,
    pub status: Option<String>,
    pub aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa: Option<i32>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(Account);

/// `Topic` (`topic.rb`): Rails fills `created_at` and `updated_at`.
#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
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
crate::ser_model!(Topic);

/// `Subscriber` (`subscriber.rb`: `self.primary_key = "nick"`).
#[model(table_name = "subscribers")]
pub struct Subscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
    /// A plain column; the key is `nick`.
    #[column(name = "id")]
    pub id_: Option<i64>,
    #[column(default)]
    pub books_count: Option<i32>,
    #[column(default)]
    pub update_count: Option<i32>,
}
crate::ser_model!(Subscriber);

/// The `developers_projects` join table (no key).
#[model(table_name = "developers_projects", primary_key = none)]
pub struct DevelopersProject {
    pub developer_id: Option<i64>,
    pub project_id: Option<i64>,
    pub joined_on: Option<Date>,
    #[column(default)]
    pub access_level: Option<i32>,
}
crate::ser_model!(DevelopersProject);

// ---- HasManyThroughFixture (`fixtures_test.rb:648`) ---------------------------------------

/// `make_model "ParrotTreasure"` with `self.table_name = "parrots_treasures"`.
#[model(table_name = "parrots_treasures", primary_key = none)]
#[belongs_to(parrot: RenamedJoinParrot, foreign_key = parrot_id)]
#[belongs_to(treasure: TreasureRow, foreign_key = treasure_id)]
pub struct HabtmNamedParrotTreasure {
    pub parrot_id: Option<Id<RenamedJoinParrot>>,
    pub treasure_id: Option<Id<TreasureRow>>,
}

/// `make_model "Parrot"` with `has_many :parrot_treasures` (table `parrots_treasures`) and
/// `has_many :treasures, through: :parrot_treasures`.
#[model(table_name = "parrots")]
#[has_many(parrot_treasures: HabtmNamedParrotTreasure, foreign_key = parrot_id)]
#[has_many(treasures: TreasureRow, through = parrot_treasures, source = treasure)]
pub struct RenamedJoinParrot {
    pub id: Id<RenamedJoinParrot>,
    pub name: Option<String>,
}

/// `make_model "ParrotTreasure"` with the default table name, `parrot_treasures`.
#[model(table_name = "parrot_treasures", primary_key = none)]
#[belongs_to(parrot: DefaultJoinParrot, foreign_key = parrot_id)]
#[belongs_to(treasure: TreasureRow, foreign_key = treasure_id)]
pub struct ParrotTreasure {
    pub parrot_id: Option<Id<DefaultJoinParrot>>,
    pub treasure_id: Option<Id<TreasureRow>>,
}

/// `make_model "Parrot"` over the default-named join model.
#[model(table_name = "parrots")]
#[has_many(parrot_treasures: ParrotTreasure, foreign_key = parrot_id)]
#[has_many(treasures: TreasureRow, through = parrot_treasures, source = treasure)]
pub struct DefaultJoinParrot {
    pub id: Id<DefaultJoinParrot>,
    pub name: Option<String>,
}

/// `make_model "Parrot"` with `has_and_belongs_to_many :treasures` (`load_has_and_belongs_to_many`).
#[model(table_name = "parrots")]
#[has_and_belongs_to_many(treasures: TreasureRow, join_table = "parrots_treasures", foreign_key = "parrot_id", association_foreign_key = "treasure_id")]
pub struct HabtmParrot {
    pub id: Id<HabtmParrot>,
    pub name: Option<String>,
}

// ---- FoxyFixturesTest#test_namespaced_models ----------------------------------------------

/// A Ruby `Hash` held by a store.
pub type Hash = BTreeMap<String, Value>;

/// `Admin::Account` (`admin/account.rb`): `has_many :users`.
#[model(table_name = "admin_accounts")]
#[has_many(users: AdminUser, foreign_key = account_id)]
pub struct AdminAccount {
    pub id: Id<AdminAccount>,
    pub name: Option<String>,
}
crate::ser_model!(AdminAccount);

/// `Admin::User` (`admin/user.rb`): `belongs_to :account`; `settings`, `parent`, `spouse`,
/// `configs`, `preferences`, `json_data`, `json_data_empty` and `params` are stores (a NULL or
/// blank text reads as `{}`), `json_options` a JSON column.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "admin_users")]
#[belongs_to(account: AdminAccount, foreign_key = account_id)]
pub struct AdminUser {
    pub id: Id<AdminUser>,
    pub name: Option<String>,
    pub settings: Option<Serialized<Hash>>,
    pub parent: Option<Serialized<Hash>>,
    pub spouse: Option<Serialized<Hash>>,
    pub configs: Option<Serialized<Hash>>,
    #[column(default)]
    pub preferences: Option<Serialized<Hash>>,
    pub json_data: Option<Serialized<Hash>>,
    #[column(default)]
    pub json_data_empty: Option<Serialized<Hash>>,
    pub params: Option<Serialized<Hash>>,
    pub account_id: Option<Id<AdminAccount>>,
    pub json_options: Option<Json<Value>>,
}

impl Ser for AdminUser {
    fn ser(&self) -> Value {
        let store = |s: &Option<Serialized<Hash>>| {
            serde_json::to_value(s.as_ref().map(|s| s.0.clone()).unwrap_or_default())
                .unwrap_or(Value::Null)
        };
        serde_json::json!({
            "__record": "Admin::User",
            "attributes": {
                "id": self.id.into_inner(),
                "name": self.name,
                "settings": store(&self.settings),
                "parent": store(&self.parent),
                "spouse": store(&self.spouse),
                "configs": store(&self.configs),
                "preferences": store(&self.preferences),
                "json_data": store(&self.json_data),
                "json_data_empty": store(&self.json_data_empty),
                "params": store(&self.params),
                "account_id": self.account_id.map(Id::into_inner),
                "json_options": self.json_options.as_ref().map(|j| j.0.clone()),
            }
        })
    }
}

// ---- SameNameDifferentDatabaseFixturesTest ------------------------------------------------

/// `OtherDog` (`other_dog.rb`): `self.table_name = "dogs"` on the second database (`arunit2`).
#[model(table_name = "dogs")]
pub struct OtherDog {
    pub id: Id<OtherDog>,
    pub trainer_id: Option<i32>,
    pub breeder_id: Option<i32>,
    pub dog_lover_id: Option<i32>,
    pub alias: Option<String>,
}
crate::ser_model!(OtherDog);

pub mod cpk {
    //! `Cpk::Post` / `Cpk::PostsTag` / `Cpk::Tag`: the struct names match the `model_class:`
    //! the YAML names.
    #![allow(missing_docs)]
    use loco_orm::prelude::*;

    /// `Cpk::Tag`.
    #[model(table_name = "cpk_tags")]
    pub struct Tag {
        pub id: Id<Tag>,
        pub name: String,
    }

    impl crate::ser::Ser for Tag {
        fn ser(&self) -> serde_json::Value {
            let mut v = crate::ser::record(self);
            v["__record"] = serde_json::Value::String("Cpk::Tag".into());
            v
        }
    }

    /// `Cpk::PostsTag`: `belongs_to :post, foreign_key: %i[post_title post_author]`,
    /// `belongs_to :tag`.
    #[model(table_name = "cpk_posts_tags")]
    #[belongs_to(tag: Tag, foreign_key = tag_id)]
    pub struct PostsTag {
        pub id: Id<PostsTag>,
        pub post_title: Option<String>,
        pub post_author: Option<String>,
        pub tag_id: Option<Id<Tag>>,
    }

    /// `Cpk::Post`: keyed by `(title, author)`; `has_many :posts_tags, foreign_key:
    /// %i[post_title post_author]`, `has_many :tags, through: :posts_tags`.
    #[model(table_name = "cpk_posts", primary_key = (title, author))]
    #[has_many(posts_tags: PostsTag, foreign_key = (post_title, post_author))]
    #[has_many(tags: Tag, through = posts_tags, source = tag)]
    pub struct Post {
        pub title: String,
        pub author: String,
    }
}

/// `TrafficLight` (`traffic_light.rb`): `serialize :state, type: Array`, `serialize
/// :long_state, type: Array`.
#[model(table_name = "traffic_lights")]
pub struct TrafficLight {
    pub id: Id<TrafficLight>,
    pub location: Option<String>,
    pub state: Option<Serialized<Vec<String>>>,
    pub long_state: Serialized<Vec<String>>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}

// ---- FixturesWithForeignKeyViolationsTest -------------------------------------------------

/// `FkObjectToPointTo`: `has_many :fk_pointing_to_non_existent_objects`.
#[model(table_name = "fk_object_to_point_tos")]
pub struct FkObjectToPointTo {
    pub id: Id<FkObjectToPointTo>,
}

/// `FkPointingToNonExistentObject`: `belongs_to :fk_object_to_point_to`.
#[model(table_name = "fk_pointing_to_non_existent_objects")]
#[belongs_to(fk_object_to_point_to: FkObjectToPointTo, foreign_key = fk_object_to_point_to_id)]
pub struct FkPointingToNonExistentObject {
    pub id: Id<FkPointingToNonExistentObject>,
    pub fk_object_to_point_to_id: Id<FkObjectToPointTo>,
}

// ---- FixturesTest#test_inserts_with_pre_and_suffix ----------------------------------------

/// `Class.new(ActiveRecord::Base) { def self.name = "OtherTopic" }` under
/// `table_name_prefix = "prefix_"` and `table_name_suffix = "_suffix"`: its table is
/// `prefix_other_topics_suffix`.
#[model(table_prefix = "prefix_", table_suffix = "_suffix")]
pub struct OtherTopic {
    pub id: Id<OtherTopic>,
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub author_email_address: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    pub bonus_time: Option<Time>,
    pub last_read: Option<Date>,
    pub content: Option<String>,
    #[column(default)]
    pub approved: Option<bool>,
    #[column(default)]
    pub replies_count: Option<i32>,
    pub parent_id: Option<i32>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
