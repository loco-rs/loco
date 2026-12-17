//! Unit XC (D2226): models of the eager/association rows that take raw SQL text in an association scope.
//!
//! - [`XcRating`] (`rating.rb`): `has_many :taggings_with_no_tag, -> { joins("LEFT OUTER JOIN tags ON tags.id = taggings.tag_id").where("tags.id": nil) }`.
#![allow(missing_docs)]

use crate::ar::assoc::t3::Tag;
use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::Value;

#[model(table_name = "ratings")]
#[has_many(taggings_with_no_tag: XcTagging, as = taggable,
    scope = |q| q.joins_sql("LEFT OUTER JOIN tags ON tags.id = taggings.tag_id").filter(loco_orm::raw::condition("tags.id IS NULL")))]
pub struct XcRating {
    pub id: Id<XcRating>,
    pub comment_id: Option<i32>,
    pub value: Option<i32>,
}
crate::ser_model!(XcRating);

#[model(table_name = "taggings")]
pub struct XcTagging {
    pub id: Id<XcTagging>,
    pub tag_id: Option<Id<Tag>>,
    pub super_tag_id: Option<i32>,
    #[polymorphic(XcRating = "Rating")]
    pub taggable: XcTaggingTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XcTagging);

/// `Client` read from `companies` (no associations).
#[model(table_name = "companies")]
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
#[model(table_name = "companies")]
#[has_many(clients_sorted_desc: XcClient, foreign_key = firm_id,
    scope = |q| q.order(loco_orm::sql::raw_expr::<i64>("id DESC")))]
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
#[model(table_name = "authors")]
#[has_many(posts_with_comments_sorted_by_comment_id: crate::ar::assoc::k1::Post, foreign_key = author_id,
    scope = |q| q.left_joins(crate::ar::assoc::k1::Post::comments).order(crate::ar::assoc::k1::Comment::id))]
#[has_many(posts: crate::ar::assoc::k1::Post, foreign_key = author_id)]
#[has_many(comments_for_first_author: crate::ar::assoc::k1::Comment, through = posts, source = comments,
    scope = |q| q.joins(crate::ar::assoc::k1::Comment::post).filter(loco_orm::raw::condition("posts.author_id = 1")))]
#[has_many(categorizations: crate::ar::assoc::k1::Categorization, foreign_key = author_id)]
#[has_many(categories: crate::ar::assoc::k1::Category, through = categorizations, source = category)]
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

/// `VerySpecialComment < Comment`, read from `comments`.
#[model(table_name = "comments")]
#[belongs_to(post: XcPost)]
pub struct XcVsComment {
    pub id: Id<XcVsComment>,
    pub post_id: Id<XcPost>,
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
    pub updated_at: Option<chrono::NaiveDateTime>,
    pub deleted_at: Option<chrono::NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}
crate::ser_model!(XcVsComment);

/// `Post`: `has_one :very_special_comment_with_string_joins, -> { joins("JOIN posts AS p1 ON comments.post_id = p1.id")
/// .where.not(p1: { id: 999999 }) }, class_name: "VerySpecialComment"`.
#[model(table_name = "posts")]
#[has_one(very_special_comment_with_string_joins: XcVsComment, foreign_key = post_id,
    scope = |q| q.filter(XcVsComment::type_.eq("VerySpecialComment"))
        .joins_sql("JOIN posts AS p1 ON comments.post_id = p1.id")
        .filter(loco_orm::raw::condition("p1.id != 999999")))]
pub struct XcPost {
    pub id: Id<XcPost>,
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
    pub deleted_at: Option<chrono::NaiveDateTime>,
}
crate::ser_model!(XcPost);
