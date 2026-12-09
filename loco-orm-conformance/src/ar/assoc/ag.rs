//! Unit AG (D392): models of the association write rows (`restrict_with_error`).
#![allow(missing_docs)]

use super::e3::EAccount;
use super::f2::RestrictedChild;
use loco_orm::prelude::*;

/// `RestrictedWithErrorFirm` (`company.rb`): `has_many :companies, foreign_key: "client_of",
/// dependent: :restrict_with_error`.
#[model(table = "companies")]
#[has_many(companies: RestrictedChild, foreign_key = client_of, dependent = restrict_with_error)]
pub struct AgRestrictedErrorMany {
    pub id: Id<AgRestrictedErrorMany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(AgRestrictedErrorMany);

/// `RestrictedWithErrorFirm` (`company.rb`): `has_one :account, foreign_key: "firm_id",
/// dependent: :restrict_with_error`.
#[model(table = "companies")]
#[has_one(account: EAccount, foreign_key = firm_id, dependent = restrict_with_error)]
pub struct AgRestrictedErrorOne {
    pub id: Id<AgRestrictedErrorOne>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(AgRestrictedErrorOne);

// ---- eager_test.rb L1472: a polymorphic `has_many` and `belongs_to` over a target's `name` (D447) ----

/// `Author` (`authors`): `has_many :essays, as: :writer, primary_key: :name`.
#[model(table = "authors")]
#[has_many(essays: AgEssay, as = writer, primary_key = name)]
pub struct AgAuthor {
    pub id: Id<AgAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(AgAuthor);

/// `Essay` (`essays`): `belongs_to :writer, primary_key: :name, polymorphic: true`.
#[model(table = "essays")]
pub struct AgEssay {
    pub id: Id<AgEssay>,
    pub r#type: Option<String>,
    pub name: Option<String>,
    #[morph_to(AgAuthor = "Author", primary_key = name)]
    pub writer: Option<AgEssayWriter>,
    pub category_id: Option<String>,
    pub author_id: Option<String>,
    pub book_id: Option<i64>,
}
crate::ser_model!(AgEssay);

impl crate::ser::Ser for AgEssayWriterRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::AgAuthor(a) => a.ser(),
        }
    }
}

/// `Sponsor` (`sponsor.rb`) with both names over the one pair: `belongs_to :sponsorable,
/// polymorphic: true` and `belongs_to :thing, polymorphic: true, foreign_type: :sponsorable_type,
/// foreign_key: :sponsorable_id` (D447). `thing` is an alias of `sponsorable`: a write through
/// either sets the pair both read.
#[model(table = "sponsors")]
pub struct AgSponsor {
    pub id: Id<AgSponsor>,
    pub club_id: Option<i32>,
    #[morph_to(crate::ar::assoc::ah::AhMember = "Member", no_from)]
    pub sponsorable: Option<AgSponsorable>,
    #[morph_to(crate::ar::assoc::ah::AhMember = "Member", no_from, foreign_type = sponsorable_type, foreign_key = sponsorable_id)]
    pub thing: Option<AgThing>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(AgSponsor);

impl crate::ser::Ser for AgSponsorableRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::AhMember(m) => m.ser(),
        }
    }
}

impl crate::ser::Ser for AgThingRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::AhMember(m) => m.ser(),
        }
    }
}
