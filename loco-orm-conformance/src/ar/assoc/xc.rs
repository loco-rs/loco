//! Unit XC (D2226): models of the eager/association rows that take raw SQL text in an association scope.
//!
//! - [`XcRating`] (`rating.rb`): `has_many :taggings_with_no_tag, -> { joins("LEFT OUTER JOIN tags ON tags.id = taggings.tag_id").where("tags.id": nil) }`.
#![allow(missing_docs)]

use crate::ar::assoc::t3::Tag;
use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::Value;

#[model(table = "ratings")]
#[has_many(taggings_with_no_tag: XcTagging, as = taggable,
    scope = |q| q.join_sql("LEFT OUTER JOIN tags ON tags.id = taggings.tag_id").filter(loco_orm::raw::condition("tags.id IS NULL")))]
pub struct XcRating {
    pub id: Id<XcRating>,
    pub comment_id: Option<i32>,
    pub value: Option<i32>,
}
crate::ser_model!(XcRating);

#[model(table = "taggings")]
pub struct XcTagging {
    pub id: Id<XcTagging>,
    pub tag_id: Option<Id<Tag>>,
    pub super_tag_id: Option<i32>,
    #[morph_to(XcRating = "Rating")]
    pub taggable: XcTaggingTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XcTagging);

/// `Client` read from `companies` (no associations).
#[model(table = "companies")]
pub struct XcClient {
    pub id: Id<XcClient>,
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
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(XcClient);

/// `Firm`: `has_many :clients_sorted_desc, -> { order "id DESC" }, class_name: "Client"`: the order is text.
#[model(table = "companies")]
#[has_many(clients_sorted_desc: XcClient, foreign_key = firm_id,
    scope = |q| q.order_by(loco_orm::sql::raw_expr::<i64>("id DESC")))]
pub struct XcFirm {
    pub id: Id<XcFirm>,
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
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(XcFirm);

/// `Author`: `has_many :posts_with_comments_sorted_by_comment_id, -> { includes(:comments).order("comments.id") }, class_name: "Post"`.
#[model(table = "authors")]
#[has_many(posts_with_comments_sorted_by_comment_id: crate::ar::assoc::k1::Post, foreign_key = author_id,
    scope = |q| q.left_join(crate::ar::assoc::k1::Post::comments).order_by(crate::ar::assoc::k1::Comment::id))]
pub struct XcAuthor {
    pub id: Id<XcAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(XcAuthor);
