//! Unit MI / D262: models for rows that need a declaration no shared model has.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `UniqueReply`: `validates_uniqueness_of :content, scope: "parent_id"` over the topics table.
///
/// The scope is mirrored. Rails' `type IN (..)` filter on the rule's own query is not: a rule
/// here reads every row of its declaring model's table, so the filter would match nothing extra
/// in these ports. A `SillyUniqueReply` (same table, same rule) therefore collides with it, and
/// a reply without the rule does not (`sti-unique-defining-class`).
#[model(table_name = "topics")]
pub struct MiUniqueReply {
    pub id: Id<MiUniqueReply>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[validate(uniqueness(scope = parent_id))]
    pub content: Option<String>,
    pub parent_id: Option<i64>,
}
crate::ser_model!(MiUniqueReply);

/// `Reply`: no rule.
#[model(table_name = "topics")]
pub struct MiPlainReply {
    pub id: Id<MiPlainReply>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub content: Option<String>,
    pub parent_id: Option<i64>,
}
crate::ser_model!(MiPlainReply);

/// `Wizard` (`validates_uniqueness_of :name`) and `IneptWizard` (`validates_uniqueness_of :city`)
/// with their subclasses `Conjurer` and `Thaumaturgist`: one table, one set of rules.
#[model(table_name = "inept_wizards")]
pub struct MiWizard {
    pub id: Id<MiWizard>,
    #[validate(uniqueness)]
    pub name: String,
    #[validate(uniqueness)]
    pub city: String,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(MiWizard);

/// `Cpk::BookWithUniqueRevision` (`uniqueness_validation_test.rb`): `validates_uniqueness_of :revision`
/// over the composite-key `cpk_books`, so the rule excludes the record itself by the whole key.
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
pub struct MiBookUniqueRevision {
    pub author_id: i32,
    pub id: i32,
    pub title: Option<String>,
    #[validate(uniqueness)]
    pub revision: Option<i32>,
}
crate::ser_model!(MiBookUniqueRevision);

/// `Firm < Company` with the virtual `attribute :metadata, :json` of `inheritance_test.rb:402`: a
/// `#[transient]` field, which the record serialization does not list, so `ser` adds it as Rails
/// reads it (`nil` until assigned).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(
    table_name = "companies",
    sti(column = type_, kinds = [crate::ar::assoc::t2::WhichCompany::Firm])
)]
pub struct MiMetaFirm {
    pub id: Id<MiMetaFirm>,
    #[column(name = "type")]
    pub type_: crate::ar::assoc::t2::WhichCompany,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
    #[transient]
    pub metadata: Option<String>,
}

impl crate::ser::Ser for MiMetaFirm {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["metadata"] = serde_json::json!(self.metadata);
        v
    }
}

/// `Company` with `type` as plain text (`inheritance_test.rb:46`): the stored discriminator is read
/// back as written, including a blank one that Rails' `Company` reads as the base class.
#[model(table_name = "companies")]
pub struct MiBlankCompany {
    pub id: Id<MiBlankCompany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
}
crate::ser_model!(MiBlankCompany);

/// The class names `SillyReply` stores in `topics.type`.
#[db_enum]
pub enum MiTopicKind {
    #[stored("SillyReply")]
    SillyReply,
}

/// `SillyReply < Topic` (`reply.rb`): a single-table subclass, so every read adds
/// `"topics"."type" = 'SillyReply'` (`bind_parameter_test.rb`'s statement-cache rows).
#[model(table_name = "topics", sti(column = type_, kinds = [MiTopicKind::SillyReply]))]
pub struct MiSillyReply {
    pub id: Id<MiSillyReply>,
    #[column(name = "type")]
    pub type_: MiTopicKind,
}
crate::ser_model!(MiSillyReply);

/// `Book` (`book.rb`) with every stamp Rails manages under `record_timestamps`:
/// `created_at`, `updated_at` (datetimes) and `updated_on` (a date). `Model::CREATED_AT` and
/// `UPDATED_AT` are slices, so a write stamps `updated_at` and `updated_on` together
/// (`timestamp-second-pair`; `statement_cache_test`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "books")]
pub struct MiBook {
    pub id: Id<MiBook, i32>,
    pub author_id: Option<i64>,
    pub format: Option<String>,
    pub format_record_id: Option<i32>,
    pub format_record_type: Option<String>,
    pub name: Option<String>,
    #[column(default)]
    pub status: Option<crate::ar::rq::RqStatus>,
    #[column(default)]
    pub last_read: Option<crate::int_enums::LastRead>,
    pub nullable_status: Option<i32>,
    #[column(default)]
    pub language: Option<i32>,
    #[column(default)]
    pub author_visibility: Option<i32>,
    #[column(default)]
    pub illustrator_visibility: Option<i32>,
    #[column(default)]
    pub font_size: Option<i32>,
    #[column(default)]
    pub difficulty: Option<i32>,
    pub rating: Option<f64>,
    #[column(default)]
    pub cover: Option<String>,
    #[column(default)]
    pub symbol_status: Option<String>,
    pub isbn: Option<String>,
    pub external_id: Option<String>,
    pub original_name: Option<String>,
    pub published_on: Option<NaiveDateTime>,
    pub boolean_status: Option<bool>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_on: Option<Date>,
}
crate::ser_model!(MiBook);

/// `Owner` (`owner.rb`): `has_many :pets, -> { order "pets.name desc" }` with
/// `accepts_nested_attributes_for :pets` (which implies `autosave`; the port reaches the pet
/// through `Graph::update`), `updated_at` managed (`touch_later_test`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "owners")]
#[has_many(pets: MiPet, foreign_key = owner_id, scope = |q| q.order(MiPet::name.desc()), autosave)]
pub struct MiOwner {
    #[primary_key]
    pub owner_id: Id<MiOwner>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
    pub happy_at: Option<NaiveDateTime>,
}
crate::ser_model!(MiOwner);

/// `Pet` (`pet.rb`): `belongs_to :owner, touch: true`.
#[model(table_name = "pets")]
#[belongs_to(owner: MiOwner, foreign_key = owner_id, touch)]
pub struct MiPet {
    #[primary_key]
    pub pet_id: Id<MiPet>,
    pub name: Option<String>,
    pub owner_id: Option<Id<MiOwner>>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(MiPet);
