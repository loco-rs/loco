//! Unit AG (D392): models of the association write rows (`restrict_with_error`).
#![allow(missing_docs)]

use super::e3::EAccount;
use super::f2::RestrictedChild;
use loco_orm::prelude::*;

/// `RestrictedWithErrorFirm` (`company.rb`): `has_many :companies, foreign_key: "client_of",
/// dependent: :restrict_with_error`.
#[model(table_name = "companies")]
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
#[model(table_name = "companies")]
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
#[model(table_name = "authors")]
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

/// `Human` (`humans`), a writer of essays.
#[model(table_name = "humans")]
pub struct AgHuman {
    pub id: Id<AgHuman>,
    pub name: String,
}
crate::ser_model!(AgHuman);

/// `Essay` (`essays`): `belongs_to :writer, primary_key: :name, polymorphic: true`, `belongs_to :author, primary_key: :name`.
#[model(table_name = "essays")]
#[belongs_to(author: AgAuthor, foreign_key = author_id, primary_key = name)]
pub struct AgEssay {
    pub id: Id<AgEssay>,
    pub r#type: Option<String>,
    pub name: Option<String>,
    #[polymorphic(AgAuthor = "Author", primary_key = name, AgHuman = "Human", primary_key = name)]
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
            Self::AgHuman(h) => h.ser(),
        }
    }
}

/// `Sponsor` (`sponsor.rb`) with both names over the one pair: `belongs_to :sponsorable,
/// polymorphic: true` and `belongs_to :thing, polymorphic: true, foreign_type: :sponsorable_type,
/// foreign_key: :sponsorable_id` (D447). `thing` is an alias of `sponsorable`: a write through
/// either sets the pair both read.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "sponsors")]
pub struct AgSponsor {
    pub id: Id<AgSponsor>,
    pub club_id: Option<i32>,
    #[polymorphic(crate::ar::assoc::ah::AhMember = "Member", no_from)]
    pub sponsorable: Option<AgSponsorable>,
    #[polymorphic(crate::ar::assoc::ah::AhMember = "Member", no_from, foreign_type = sponsorable_type, foreign_key = sponsorable_id)]
    pub thing: Option<AgThing>,
    #[polymorphic(crate::ar::assoc::ah::AhMember = "Member", no_from, foreign_type = sponsorable_type, foreign_key = sponsorable_id, scope = ernie)]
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

/// `Sponsor` with `sponsorable` closed over `Member` and `Firm`, for the rows that move the
/// reference's type (`sponsorable_type = "Firm"`): a typed write sets the pair together.
#[model(table_name = "sponsors")]
pub struct AgSponsorMf {
    pub id: Id<AgSponsorMf>,
    pub club_id: Option<i32>,
    #[polymorphic(
        crate::ar::assoc::ah::AhMember = "Member",
        crate::ar::eg::EgFirm = "Firm",
        no_from
    )]
    pub sponsorable: Option<AgSponsorMfTarget>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(AgSponsorMf);

impl crate::ser::Ser for AgSponsorMfTargetRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::AhMember(m) => m.ser(),
            Self::EgFirm(f) => f.ser(),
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
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "sharded_blog_posts", primary_key = (blog_id, id))]
pub struct AgShPost {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub title: Option<String>,
    #[polymorphic(crate::ar::cr::ShBlogPost = "Sharded::BlogPost", id = (blog_id, parent_id), no_from)]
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
#[model(table_name = "attachments")]
pub struct AgAttachment {
    pub id: Id<AgAttachment>,
    #[polymorphic(crate::schema::a::Author = "Author", no_from)]
    pub record: AgAttachmentRecordOf,
}
crate::ser_model!(AgAttachment);

/// `Translation` (`translation.rb`): `belongs_to :attachment, autosave: true`.
#[model(table_name = "translations")]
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

// ---- eager_test.rb: a nested preload under a polymorphic `belongs_to` (D546) -----------------

/// `Author` with `has_one :post`.
#[model(table_name = "authors")]
#[has_one(post: AgNestedPost, foreign_key = author_id)]
pub struct AgNestedAuthor {
    pub id: Id<AgNestedAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(AgNestedAuthor);

/// `Post` with `has_one :first_comment, -> { order(:id) }`.
#[model(table_name = "posts")]
#[has_one(first_comment: AgNestedComment, foreign_key = post_id, scope = |q| q.order(AgNestedComment::id.asc()))]
pub struct AgNestedPost {
    pub id: Id<AgNestedPost>,
    pub author_id: Option<Id<AgNestedAuthor>>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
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
crate::ser_model!(AgNestedPost);

/// `Sponsor`: `belongs_to :sponsorable, polymorphic: true`, over `Author` and `Member`.
#[model(table_name = "sponsors")]
pub struct AgNestedSponsor {
    pub id: Id<AgNestedSponsor>,
    pub club_id: Option<i32>,
    #[polymorphic(AgNestedAuthor = "Author", crate::ar::na::Member = "Member", no_from)]
    pub sponsorable: Option<AgNestedSponsorable>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(AgNestedSponsor);

/// `Comment`: the rows `first_comment` reads.
#[model(table_name = "comments")]
pub struct AgNestedComment {
    pub id: Id<AgNestedComment>,
    pub post_id: Id<AgNestedPost>,
    pub body: String,
    #[column(name = "type")]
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
crate::ser_model!(AgNestedComment);

// ---- eager_load_nested_include_test.rb: `includes(:shape, { paint: :non_poly })` (D546) ----------

/// `Circle`.
#[model(table_name = "circles")]
pub struct AgCircle {
    pub id: Id<AgCircle>,
}
/// `Square`.
#[model(table_name = "squares")]
pub struct AgSquare {
    pub id: Id<AgSquare>,
}
/// `Triangle`.
#[model(table_name = "triangles")]
pub struct AgTriangle {
    pub id: Id<AgTriangle>,
}
/// `NonPolyOne`.
#[model(table_name = "non_poly_ones")]
pub struct AgNonPolyOne {
    pub id: Id<AgNonPolyOne>,
}
/// `NonPolyTwo`.
#[model(table_name = "non_poly_twos")]
pub struct AgNonPolyTwo {
    pub id: Id<AgNonPolyTwo>,
}
/// `PaintColor`: `belongs_to :non_poly, foreign_key: "non_poly_one_id"`.
#[model(table_name = "paint_colors")]
#[belongs_to(non_poly: AgNonPolyOne, foreign_key = non_poly_one_id)]
pub struct AgPaintColor {
    pub id: Id<AgPaintColor>,
    pub non_poly_one_id: Option<Id<AgNonPolyOne>>,
}
/// `PaintTexture`: `belongs_to :non_poly, foreign_key: "non_poly_two_id"`.
#[model(table_name = "paint_textures")]
#[belongs_to(non_poly: AgNonPolyTwo, foreign_key = non_poly_two_id)]
pub struct AgPaintTexture {
    pub id: Id<AgPaintTexture>,
    pub non_poly_two_id: Option<Id<AgNonPolyTwo>>,
}
/// `ShapeExpression`: two polymorphic `belongs_to`s, `shape` and `paint`.
#[model(table_name = "shape_expressions")]
pub struct AgShapeExpression {
    pub id: Id<AgShapeExpression>,
    #[polymorphic(
        AgCircle = "Circle",
        AgSquare = "Square",
        AgTriangle = "Triangle",
        no_from
    )]
    pub shape: Option<AgShape>,
    #[polymorphic(AgPaintColor = "PaintColor", AgPaintTexture = "PaintTexture", no_from)]
    pub paint: Option<AgPaint>,
}

/// `Developer` of `relation_merging (using a proc argument)`: `has_many :comments, ->(developer)
/// { where(body: "I'm #{developer.name}") }` and `has_many :ratings, through: :comments`.
#[model(table_name = "developers")]
#[has_many(comments: AgDevComment, foreign_key = developer_id,
    scope_with = |q, dev| q.filter(AgDevComment::body.eq(format!("I'm {}", dev.name.clone().unwrap_or_default()))))]
#[has_many(ratings: AgDevRating, through = comments, source = ratings)]
pub struct AgDev {
    pub id: Id<AgDev>,
    pub name: Option<String>,
}
/// `Comment`, as the developer's comments: `has_many :ratings`.
#[model(table_name = "comments")]
#[has_many(ratings: AgDevRating, foreign_key = comment_id)]
pub struct AgDevComment {
    pub id: Id<AgDevComment>,
    pub post_id: i64,
    pub body: String,
    pub developer_id: Option<i64>,
}
/// `Rating`.
#[model(table_name = "ratings")]
pub struct AgDevRating {
    pub id: Id<AgDevRating>,
    pub comment_id: Option<i64>,
    pub value: Option<i32>,
}
crate::ser_model!(AgDevRating);
