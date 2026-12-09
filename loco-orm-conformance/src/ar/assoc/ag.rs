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
