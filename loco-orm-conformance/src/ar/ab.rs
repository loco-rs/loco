//! Unit AB (D200): the models of the `autosave_association_test` and
//! `belongs_to_associations_test` remainders.
#![allow(missing_docs)]

use loco_orm::prelude::*;

use crate::ar::assoc::k1::Toy;

/// `Post` as `tagging.rb`'s polymorphic target reads it: the `tags_count` its taggings count,
/// `has_many :taggings, as: :taggable` and `has_many :tags, through: :taggings`.
#[model(table_name = "posts")]
#[has_many(taggings: CountingTagging, as = taggable)]
#[has_many(tags: AbTag, through = taggings, source = tag)]
#[has_many(taggings_with_delete_all: CountingTagging, as = taggable, dependent = delete_all, counter_cache = taggings_with_delete_all_count)]
#[has_many(taggings_with_destroy: CountingTagging, as = taggable, dependent = delete, counter_cache = taggings_with_destroy_count)]
pub struct CountedTaggedPost {
    pub id: Id<CountedTaggedPost>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub taggings_with_delete_all_count: Option<i32>,
    #[column(default)]
    pub taggings_with_destroy_count: Option<i32>,
}
crate::ser_model!(CountedTaggedPost);

/// A `tags` row.
#[model(table_name = "tags")]
pub struct AbTag {
    pub id: Id<AbTag>,
    pub name: Option<String>,
}
crate::ser_model!(AbTag);

/// `Comment`, the second target of `Tagging#taggable`; its table has `tags_count` too.
#[model(table_name = "comments")]
pub struct CountedTaggedComment {
    pub id: Id<CountedTaggedComment>,
    #[column(default)]
    pub tags_count: Option<i32>,
}
crate::ser_model!(CountedTaggedComment);

/// `Tagging`: `belongs_to :taggable, polymorphic: true, counter_cache: :tags_count`.
#[model(table_name = "taggings")]
#[belongs_to(tag: AbTag)]
pub struct CountingTagging {
    pub id: Id<CountingTagging>,
    pub tag_id: Option<Id<AbTag>>,
    #[polymorphic(CountedTaggedPost = "Post", CountedTaggedComment = "Comment", counter_cache = tags_count)]
    pub taggable: CountingTaggingTaggable,
}
crate::ser_model!(CountingTagging);

/// `SponsorWithTouchInverse` (`sponsor.rb`): `belongs_to :sponsorable, polymorphic: true,
/// touch: true, inverse_of: :sponsors`, over a `Toy` (the one target the row reads).
#[model(table_name = "sponsors")]
pub struct SponsorWithTouchInverse {
    pub id: Id<SponsorWithTouchInverse>,
    #[polymorphic(Toy, touch)]
    pub sponsorable: SponsorWithTouchInverseSponsorable,
}
crate::ser_model!(SponsorWithTouchInverse);

// ---- `belongs_to :firm_with_primary_key` over the table it is read from ------------------------

/// The class names of `companies.type` that `Firm` and `Client` read (Rails' `Firm` has the
/// descendant `Agency`; `Client` has `SpecialClient`, `LargeClient` and `VerySpecialClient`).
#[db_enum]
pub enum WhichAbCompany {
    #[stored("Firm")]
    Firm,
    #[stored("Agency")]
    Agency,
    #[stored("Client")]
    Client,
    #[stored("SpecialClient")]
    SpecialClient,
    #[stored("LargeClient")]
    LargeClient,
    #[stored("VerySpecialClient")]
    VerySpecialClient,
}

/// `Firm < Company` with every column of `companies` (the SQL rows compare the select list).
#[model(
    table_name = "companies",
    sti(column = type_, kinds = [WhichAbCompany::Firm, WhichAbCompany::Agency])
)]
pub struct AbFirm {
    pub id: Id<AbFirm>,
    #[column(name = "type")]
    pub type_: WhichAbCompany,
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
    pub status: Option<crate::int_enums::CompanyStatus>,
}
crate::ser_model!(AbFirm);

/// `Client < Company`: `belongs_to :firm_with_primary_key, class_name: "Firm", primary_key:
/// "name", foreign_key: "firm_name"`.
#[model(
    table_name = "companies",
    sti(
        column = type_,
        kinds = [
            WhichAbCompany::Client,
            WhichAbCompany::SpecialClient,
            WhichAbCompany::LargeClient,
            WhichAbCompany::VerySpecialClient
        ]
    )
)]
#[belongs_to(firm_with_primary_key: AbFirm, foreign_key = firm_name, primary_key = name)]
pub struct AbClient {
    pub id: Id<AbClient>,
    #[column(name = "type")]
    pub type_: WhichAbCompany,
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
    pub status: Option<crate::int_enums::CompanyStatus>,
}
crate::ser_model!(AbClient);

loco_orm::alias!(
    /// Rails' name for the firm read through `firm_with_primary_key`: the table is the owner's.
    pub FirmWithPrimaryKeysCompanies = AbFirm as "firm_with_primary_keys_companies"
);

// ---- `validates_numericality_of` on a child (`autosave_association_test`) ----------------------

/// `Guitar`: `has_many :tuning_pegs, index_errors: true`.
#[model(table_name = "guitars")]
#[has_many(tuning_pegs: TuningPeg, foreign_key = guitar_id, autosave)]
pub struct Guitar {
    pub id: Id<Guitar>,
    pub color: Option<String>,
}
crate::ser_model!(Guitar);

/// `TuningPeg`: `validates_numericality_of :pitch`.
#[model(table_name = "tuning_pegs")]
pub struct TuningPeg {
    pub id: Id<TuningPeg>,
    pub guitar_id: Option<Id<Guitar>>,
    #[validate(numericality)]
    pub pitch: Option<f64>,
}
crate::ser_model!(TuningPeg);
