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
    #[morph_to(crate::ar::assoc::ah::AhMember = "Member", no_from, foreign_type = sponsorable_type, foreign_key = sponsorable_id, scope = ernie)]
    pub sponsorable_with_conditions: Option<AgSponsorableWithConditions>,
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

/// `-> { where name: "Ernie" }` on `sponsorable_with_conditions`.
fn ernie(q: Query<crate::ar::assoc::ah::AhMember>) -> Query<crate::ar::assoc::ah::AhMember> {
    q.filter(crate::ar::assoc::ah::AhMember::name.eq("Ernie"))
}

impl crate::ser::Ser for AgSponsorableWithConditionsRecord {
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

/// `Sharded::BlogPost` with `belongs_to :parent, polymorphic: true` (D447): its key is
/// `(blog_id, id)` and the parent's key spreads over `(blog_id, parent_id)`, `blog_id` being an
/// ordinary field of this model, so the reference stores `parent_type` and `parent_id` and reads
/// `blog_id` from the field.
#[model(table = "sharded_blog_posts", key = (blog_id, id))]
pub struct AgShPost {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub title: Option<String>,
    #[morph_to(crate::ar::cr::ShBlogPost = "Sharded::BlogPost", id = (blog_id, parent_id), no_from)]
    pub parent: Option<AgShParent>,
    pub revision: Option<i32>,
}
crate::ser_model!(AgShPost);

impl crate::ser::Ser for AgShParentRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::ShBlogPost(m) => m.ser(),
        }
    }
}

/// `Attachment` (`attachment.rb`): `belongs_to :record, polymorphic: true`, over `Author`.
#[model(table = "attachments")]
pub struct AgAttachment {
    pub id: Id<AgAttachment>,
    #[morph_to(crate::schema::a::Author = "Author", no_from)]
    pub record: AgAttachmentRecordOf,
}
crate::ser_model!(AgAttachment);

/// `Translation` (`translation.rb`): `belongs_to :attachment, autosave: true`.
#[model(table = "translations")]
#[belongs_to(attachment: AgAttachment, foreign_key = attachment_id, autosave)]
pub struct AgTranslation {
    pub id: Id<AgTranslation>,
    pub locale: String,
    #[column(name = "key")]
    pub key_: String,
    pub value: String,
    pub attachment_id: Option<Id<AgAttachment>>,
}
crate::ser_model!(AgTranslation);
