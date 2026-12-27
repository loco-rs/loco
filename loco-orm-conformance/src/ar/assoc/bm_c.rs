//! Unit BM (D255) models, batch c: `serialization_test.rb`, `json_serialization_test.rb`.
//!
//! A model does not derive `Serialize` itself (SPEC §2); the app adds it, and a loaded wrapper
//! (`.includes(..)`) then serializes as the model's fields plus one key per loaded relation.
#![allow(unused_imports, missing_docs)]
use loco_orm::prelude::*;

/// `Author` (`authors`) with `has_many :posts` and `has_many :serialized_posts` (`author.rb`).
#[derive(serde::Serialize)]
#[model(table_name = "authors")]
#[has_many(posts: BmcPost, foreign_key = author_id)]
#[has_many(serialized_posts: BmcSerializedPost, foreign_key = author_id)]
pub struct BmcAuthor {
    pub id: Id<BmcAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}

/// `Post` (`posts`).
#[derive(serde::Serialize)]
#[model(table_name = "posts")]
pub struct BmcPost {
    pub id: Id<BmcPost>,
    pub author_id: Option<i64>,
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

/// `SerializedPost` (`serialized_posts`): `serialize :title`, a coded document in a text column.
#[model(table_name = "serialized_posts")]
pub struct BmcSerializedPost {
    pub id: Id<BmcSerializedPost>,
    pub author_id: Option<i64>,
    pub title: AsText<Json<String>>,
}

/// `Contact` (`models/contact.rb`): a table-less Rails model built from `column` calls. loco-orm has
/// no table-less model, so this is a model over a table the tests never touch; only its serde
/// shape is used.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[derive(serde::Serialize, serde::Deserialize)]
#[model(table_name = "contacts")]
pub struct BmcContact {
    #[serde(default = "no_id")]
    pub id: Id<BmcContact>,
    pub name: Option<String>,
    pub age: Option<i32>,
    pub avatar: Option<Vec<u8>>,
    #[timestamp(none)]
    #[serde(
        serialize_with = "loco_orm::rails_time::serialize_opt",
        deserialize_with = "de_time",
        default
    )]
    pub created_at: Option<NaiveDateTime>,
    pub awesome: Option<bool>,
    #[serde(serialize_with = "ser_json", deserialize_with = "de_json", default)]
    pub preferences: Option<Json<serde_json::Value>>,
    pub alternative_id: Option<i64>,
}

/// The id of a contact whose JSON names none.
const fn no_id() -> Id<BmcContact> {
    Id::new(0)
}

/// The text `rails_time` writes, read by the attribute cast.
fn de_time<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<NaiveDateTime>, D::Error> {
    let text: Option<String> = serde::Deserialize::deserialize(d)?;
    Ok(text
        .and_then(|t| loco_orm::types::cast::datetime(&t))
        .map(|t| t.naive_utc()))
}

fn de_json<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Json<serde_json::Value>>, D::Error> {
    let value: Option<serde_json::Value> = serde::Deserialize::deserialize(d)?;
    Ok(value.map(Json))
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

/// `JSONSharedTestCases::JsonDataType` (`json_data_type`): the table the adapters' `json_test.rb`
/// setup creates (`payload`, `with_defaults`, `settings`); a test creates it on its scratch
/// database. `store_accessor :settings, :resolution` is a key of the `settings` document.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "json_data_type")]
pub struct BmcJsonDataType {
    pub id: Id<BmcJsonDataType>,
    #[column(default)]
    pub payload: Option<Json<serde_json::Value>>,
    #[column(default)]
    pub with_defaults: Option<Json<serde_json::Value>>,
    pub settings: Option<Json<serde_json::Value>>,
}
crate::ser_model!(BmcJsonDataType);

/// The same table with `payload` read leniently (`LenientJson`): stored text that is not JSON is
/// `nil` with the text kept, as in Rails.
#[model(table_name = "json_data_type")]
pub struct BmcLenientJsonData {
    pub id: Id<BmcLenientJsonData>,
    #[column(default)]
    pub payload: Option<LenientJson<serde_json::Value>>,
}

/// The PostgreSQL table's `objects` column alone (`json[]` / `jsonb[]`).
#[model(table_name = "json_data_type")]
pub struct BmcJsonArrayData {
    pub id: Id<BmcJsonArrayData>,
    pub objects: Option<Vec<Json<serde_json::Value>>>,
}

/// `JSONSharedTestCases::MySettings`: the coder class of `serialize :settings`, typed.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BmcMySettings(pub std::collections::BTreeMap<String, String>);

/// The same table with `settings` typed as `MySettings`.
#[model(table_name = "json_data_type")]
pub struct BmcTypedJsonData {
    pub id: Id<BmcTypedJsonData>,
    pub settings: Option<Json<BmcMySettings>>,
}

/// The PostgreSQL table also has `objects` (`json[]` / `jsonb[]`, a `Vec<Json<_>>` here); Rails' record carries it as an attribute.
#[model(table_name = "json_data_type")]
pub struct BmcJsonDataTypePg {
    pub id: Id<BmcJsonDataTypePg>,
    #[column(default)]
    pub payload: Option<Json<serde_json::Value>>,
    #[column(default)]
    pub with_defaults: Option<Json<serde_json::Value>>,
    pub settings: Option<Json<serde_json::Value>>,
    pub objects: Option<Vec<Json<serde_json::Value>>>,
}
crate::ser_model!(BmcJsonDataTypePg);
