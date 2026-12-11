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
