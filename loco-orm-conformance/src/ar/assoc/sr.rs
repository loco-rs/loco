//! Unit SR (D396): the models of the `serializable_hash` ports (`json_serialization_test.rb`,
//! `serialization_test.rb`). Each derives `serde::Serialize`; a model loaded with `.includes(..)`
//! serializes as its columns plus one key per loaded relation, and `loco_orm::Serializable`
//! prunes that output the way Rails' `only:` / `except:` / `include:` do.
//!
//! `SrPost#taggings` is `has_many :taggings, as: :taggable` closed over the posts: the plain
//! `taggable_id` link with the `taggable_type = 'Post'` filter, because `PostTagging`'s morph
//! column does not serialize.
#![allow(missing_docs)]

use loco_orm::model::{Draft, Model};
use loco_orm::prelude::*;

/// `Author` (`authors`): `has_many :posts`.
#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "authors")]
#[has_many(posts: SrPost, foreign_key = author_id)]
pub struct SrAuthor {
    pub id: Id<SrAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}

/// `Post` (`posts`): `has_many :comments`, `has_many :taggings, as: :taggable`.
#[derive(serde::Serialize)]
#[model(table_name = "posts")]
#[has_many(comments: SrComment, foreign_key = post_id)]
#[has_many(taggings: SrTagging, foreign_key = taggable_id, scope = |q| q.filter(SrTagging::taggable_type.eq("Post")))]
pub struct SrPost {
    pub id: Id<SrPost>,
    pub author_id: Option<Id<SrAuthor>>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    #[serde(rename = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub indestructible_tags_count: Option<i32>,
    #[column(default)]
    pub tags_with_destroy_count: Option<i32>,
    #[column(default)]
    pub tags_with_nullify_count: Option<i32>,
    pub deleted_at: Option<NaiveDateTime>,
}

/// `Comment` (`comments`).
#[derive(serde::Serialize)]
#[model(table_name = "comments")]
pub struct SrComment {
    pub id: Id<SrComment>,
    pub post_id: Id<SrPost>,
    pub body: String,
    #[column(name = "type")]
    #[serde(rename = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub author_type: Option<String>,
    pub author_id: Option<i64>,
    pub resource_id: Option<String>,
    pub resource_type: Option<String>,
    pub origin_id: Option<i32>,
    pub origin_type: Option<String>,
    pub developer_id: Option<i32>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}

/// `Tagging` (`taggings`): `belongs_to :tag`.
#[derive(serde::Serialize)]
#[model(table_name = "taggings")]
#[belongs_to(tag: SrTag)]
pub struct SrTagging {
    pub id: Id<SrTagging>,
    pub tag_id: Option<Id<SrTag>>,
    pub super_tag_id: Option<i32>,
    pub taggable_type: Option<String>,
    pub taggable_id: Option<Id<SrPost>>,
    pub comment: Option<String>,
    #[column(name = "type")]
    #[serde(rename = "type")]
    pub type_: Option<String>,
}

/// `Tag` (`tags`).
#[derive(serde::Serialize)]
#[model(table_name = "tags")]
pub struct SrTag {
    pub id: Id<SrTag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}

/// The type column `ContactSti` stores (`def type; "ContactSti" end`).
#[db_enum]
pub enum ContactStiKind {
    #[stored("ContactSti")]
    ContactSti,
}

impl serde::Serialize for ContactStiKind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str("ContactSti")
    }
}

/// `ContactSti < ActiveRecord::Base` over the fake-columns `contacts` shape plus `type`; the table
/// is never touched, the record is only built and serialized.
#[derive(serde::Serialize)]
#[model(table_name = "contacts", sti(column = type_, kinds = [ContactStiKind::ContactSti]))]
pub struct ContactSti {
    pub id: Id<ContactSti>,
    pub name: Option<String>,
    pub age: Option<i32>,
    pub avatar: Option<Vec<u8>>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    pub awesome: Option<bool>,
    #[serde(serialize_with = "ser_json")]
    pub preferences: Option<Json<serde_json::Value>>,
    pub alternative_id: Option<i64>,
    #[column(name = "type")]
    #[serde(rename = "type")]
    pub type_: ContactStiKind,
}

/// `Json<T>` has no `Serialize` of its own; the document is written as the value it holds.
#[allow(
    clippy::ref_option,
    reason = "pub signature is frozen; the tests pass &Option"
)]
fn ser_json<S: serde::Serializer>(
    v: &Option<Json<serde_json::Value>>,
    s: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(&v.as_ref().map(|j| &j.0), s)
}

// ---- modules_test.rb: module table-name prefix/suffix (D400, D395 `table_prefix`/`table_suffix`) ----

/// `MyApplication::Business::Company` under `ActiveRecord::Base.table_name_prefix = "global_"`.
#[model(table_prefix = "global_")]
pub struct Company {
    pub id: Id<Company>,
}

/// `MyApplication::Business::Company` under `ActiveRecord::Base.table_name_suffix = "_global"`.
pub mod global_suffix {
    use loco_orm::prelude::*;

    #[model(table_suffix = "_global")]
    pub struct Company {
        pub id: Id<Company>,
    }
}

/// `Prefixed::Company` and `Prefixed::Nested::Company`: the module's `table_name_prefix =
/// "prefixed_"`, which the global prefix does not replace.
pub mod prefixed {
    use loco_orm::prelude::*;

    #[model(table_prefix = "prefixed_")]
    pub struct Company {
        pub id: Id<Company>,
    }

    pub mod nested {
        use loco_orm::prelude::*;

        #[model(table_prefix = "prefixed_")]
        pub struct Company {
            pub id: Id<Company>,
        }
    }

    /// `Prefixed::Firm`: `self.table_name = "companies"`.
    #[model(table_name = "companies")]
    pub struct Firm {
        pub id: Id<Firm>,
    }
}

/// `Suffixed::Company` and `Suffixed::Nested::Company`: the module's `table_name_suffix =
/// "_suffixed"`.
pub mod suffixed {
    use loco_orm::prelude::*;

    #[model(table_suffix = "_suffixed")]
    pub struct Company {
        pub id: Id<Company>,
    }

    pub mod nested {
        use loco_orm::prelude::*;

        #[model(table_suffix = "_suffixed")]
        pub struct Company {
            pub id: Id<Company>,
        }
    }

    /// `Suffixed::Firm`: `self.table_name = "companies"`.
    #[model(table_name = "companies")]
    pub struct Firm {
        pub id: Id<Firm>,
    }
}

/// `Developer` (`developers`): the parent a `belongs_to .. default:` names (D403).
#[model(table_name = "developers")]
pub struct SrDeveloper {
    pub id: Id<SrDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
/// Rails' `Developer` also carries a `last_name` attribute no stored column backs.
impl crate::ser::Ser for SrDeveloper {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["last_name"] = serde_json::Value::Null;
        v
    }
}

/// `Temp` of `test_default`: `self.table_name = "ships"; belongs_to :developer, default: -> { david }`.
#[model(table_name = "ships")]
#[belongs_to(developer: SrDeveloper, foreign_key = developer_id, default = default_david)]
pub struct SrShipDefault {
    pub id: Id<SrShipDefault>,
    pub developer_id: Option<Id<SrDeveloper>>,
}
crate::ser_model!(SrShipDefault);

/// `Temp` of `test_default_with_lambda`: `default: -> { default_developer }`, which is
/// `Developer.first`.
#[model(table_name = "ships")]
#[belongs_to(developer: SrDeveloper, foreign_key = developer_id, default = default_first)]
pub struct SrShipDefaultFirst {
    pub id: Id<SrShipDefaultFirst>,
    pub developer_id: Option<Id<SrDeveloper>>,
}
crate::ser_model!(SrShipDefaultFirst);

/// `david`: the fixture row.
async fn default_david<M: Model, E: Executor>(
    _draft: &Draft<'_, M>,
    db: &E,
) -> Result<Option<Id<SrDeveloper>>> {
    Ok(SrDeveloper::filter(SrDeveloper::name.eq("David"))
        .first()
        .on(db)
        .await?
        .map(|d| d.id))
}

/// `Developer.first`: the lowest key.
async fn default_first<M: Model, E: Executor>(
    _draft: &Draft<'_, M>,
    db: &E,
) -> Result<Option<Id<SrDeveloper>>> {
    Ok(SrDeveloper::query().first().on(db).await?.map(|d| d.id))
}
