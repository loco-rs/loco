//! Unit EG (D203): the `associations/eager_test.rb` remainder.
//!
//! `Rating` with its two scoped polymorphic `taggings`, and `Member` with the
//! `favorite_memberships` / `super_memberships` pair over the integer `type` enum of
//! `memberships` (`SuperMembership` is 2).
#![allow(missing_docs)]

use crate::ar::assoc::t3::Tag;
use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::{json, Value};

/// `Rating`: `has_many :taggings_without_tag, -> { left_joins(:tag).where("tags.id": [nil, 0]) },
/// as: :taggable, class_name: "Tagging"`.
#[model(table_name = "ratings")]
#[has_many(taggings_without_tag: EgTagging, as = taggable,
    scope = |q| q.left_joins(EgTagging::tag).filter(Cond::any_of([Tag::id.is_null(), Tag::id.eq(Id::new(0))])))]
pub struct EgRating {
    pub id: Id<EgRating>,
    pub comment_id: Option<i32>,
    pub value: Option<i32>,
}
crate::ser_model!(EgRating);

/// `Tagging`: `belongs_to :tag`, `belongs_to :taggable, polymorphic: true` (closed over `Rating`).
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
pub struct EgTagging {
    pub id: Id<EgTagging>,
    pub tag_id: Option<Id<Tag>>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(EgRating = "Rating")]
    pub taggable: EgTaggingTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(EgTagging);

/// `SuperMembership` (`type` 2 of the enum), read as its own class.
#[model(table_name = "memberships")]
pub struct EgSuperMembership {
    pub id: Id<EgSuperMembership>,
    pub joined_on: Option<NaiveDateTime>,
    pub club_id: Option<i32>,
    pub member_id: Option<i32>,
    #[column(default)]
    pub favorite: Option<bool>,
    #[column(name = "type")]
    pub type_: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}

impl Ser for EgSuperMembership {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["__record"] = json!("SuperMembership");
        v["attributes"]["type"] = json!("SuperMembership");
        v
    }
}

/// `Member`: `has_many :super_memberships`, `has_many :favorite_memberships, -> { where(favorite:
/// true) }, class_name: "Membership"`.
#[model(table_name = "members")]
#[has_many(super_memberships: EgSuperMembership, foreign_key = member_id,
    scope = |q| q.filter(EgSuperMembership::type_.eq(2)))]
#[has_many(favorite_memberships: crate::ar::na::Membership, foreign_key = member_id,
    scope = |q| q.filter(crate::ar::na::Membership::favorite.eq(true)))]
pub struct EgMember {
    pub id: Id<EgMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(EgMember);

/// A `companies` row read as Rails' `Client` (`type` `Client`, `status` the enum's name, and
/// the `metadata` attribute the model declares over no column).
pub struct ClientRow<'a>(pub &'a crate::ar::assoc::e3::PkClient);

impl Ser for ClientRow<'_> {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self.0);
        v["__record"] = json!("Client");
        v["attributes"]["status"] = match self.0.status {
            Some(0) => json!("active"),
            Some(1) => json!("suspended"),
            _ => Value::Null,
        };
        v["attributes"]["metadata"] = Value::Null;
        v
    }
}

/// `PostWithDefaultScope`: `self.inheritance_column = :disabled`, `default_scope { order(:title) }`.
#[model(table_name = "posts", default_scope = by_title)]
pub struct EgDefaultPost {
    pub id: Id<EgDefaultPost>,
    pub author_id: Option<i64>,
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

fn by_title(q: Query<EgDefaultPost>) -> Query<EgDefaultPost> {
    q.order(EgDefaultPost::title)
}

impl Ser for EgDefaultPost {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["__record"] = json!("PostWithDefaultScope");
        v
    }
}

/// `TempAuthor` (`Class.new(ActiveRecord::Base)` over `authors`): `has_one :post, class_name:
/// "PostWithDefaultScope"` and `has_one :reordered_post, -> { reorder(title: :desc) }`.
#[model(table_name = "authors")]
#[has_one(post: EgDefaultPost, foreign_key = author_id)]
#[has_one(reordered_post: EgDefaultPost, foreign_key = author_id,
    scope = |q| q.reorder(EgDefaultPost::title.desc()))]
pub struct EgTempAuthor {
    pub id: Id<EgTempAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(EgTempAuthor);

loco_orm::alias!(
    /// Rails' `taggings_tags`: `taggings` joined a second time along `tag.taggings`.
    pub TaggingsTags = crate::ar::assoc::j1::Tagging as "taggings_tags"
);

use crate::ar::assoc::t2::WhichCompany;

/// `Firm < Company` (`has_one :account`), with the `metadata` attribute the model declares.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichCompany::Firm]))]
#[has_one(account: crate::ar::assoc::Account, foreign_key = firm_id)]
#[has_many(clients: EgClient, foreign_key = firm_id, scope = |q| q.order(EgClient::id))]
pub struct EgFirm {
    pub id: Id<EgFirm>,
    #[column(name = "type")]
    pub type_: WhichCompany,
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
}

/// `Client < Company` with the four `belongs_to :firm*` of `company.rb` that read one firm
/// table through different keys (`firm_with_condition`'s `where "1 = ?", 1` is always true).
#[model(
    table_name = "companies",
    sti(column = type_, kinds = [WhichCompany::Client, WhichCompany::VerySpecialClient])
)]
#[belongs_to(firm: EgFirm, foreign_key = client_of)]
#[belongs_to(firm_with_basic_id: EgFirm, foreign_key = firm_id)]
#[belongs_to(firm_with_other_name: EgFirm, foreign_key = client_of)]
#[belongs_to(firm_with_condition: EgFirm, foreign_key = client_of)]
pub struct EgClient {
    pub id: Id<EgClient>,
    #[column(name = "type")]
    pub type_: WhichCompany,
    pub firm_id: Option<Id<EgFirm>>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<EgFirm>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}

fn company_row<M: loco_orm::Model>(m: &M, class: &str) -> Value {
    let mut v = crate::ser::record(m);
    v["__record"] = json!(class);
    v["attributes"]["metadata"] = Value::Null;
    v
}

impl Ser for EgFirm {
    fn ser(&self) -> Value {
        company_row(self, "Firm")
    }
}

impl Ser for EgClient {
    fn ser(&self) -> Value {
        company_row(self, "Client")
    }
}

// ---- `eager_test.rb:64`: `has_many :posts, inverse_of: :author` read through an eager load --------

/// `Author` with `posts` declaring its inverse.
#[model(table_name = "authors")]
#[has_many(posts: EgInvPost, foreign_key = author_id, inverse_of = author)]
pub struct EgInvAuthor {
    pub id: Id<EgInvAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(EgInvAuthor);

/// `Post` with `author` declaring its inverse, and `comments`.
#[model(table_name = "posts")]
#[belongs_to(author: EgInvAuthor, inverse_of = posts)]
#[has_many(comments: EgInvComment, foreign_key = post_id)]
pub struct EgInvPost {
    pub id: Id<EgInvPost>,
    pub author_id: Option<Id<EgInvAuthor>>,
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
crate::ser_model!(EgInvPost);

/// `Comment` of an `EgInvPost`.
#[model(table_name = "comments")]
#[belongs_to(post: EgInvPost)]
pub struct EgInvComment {
    pub id: Id<EgInvComment>,
    pub post_id: Id<EgInvPost>,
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
crate::ser_model!(EgInvComment);
