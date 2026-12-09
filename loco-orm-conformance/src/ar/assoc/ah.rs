//! Unit AH (D393): models of the polymorphic-reference rows that name their own columns.
#![allow(missing_docs)]

use crate::ser::Ser;
use loco_orm::prelude::*;

/// `Member` (`members`).
#[model(table = "members")]
pub struct AhMember {
    pub id: Id<AhMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(AhMember);

/// `Sponsor` (`sponsors`): `belongs_to :thing, polymorphic: true, foreign_type: :sponsorable_type,
/// foreign_key: :sponsorable_id`, closed over `Member`.
#[model(table = "sponsors")]
pub struct AhSponsor {
    pub id: Id<AhSponsor>,
    pub club_id: Option<i32>,
    #[morph_to(AhMember = "Member", foreign_type = sponsorable_type, foreign_key = sponsorable_id)]
    pub thing: Option<AhThing>,
    pub sponsor_type: Option<String>,
    pub sponsor_id: Option<i64>,
}
crate::ser_model!(AhSponsor);

/// `Tagging` (`tagging.rb`) with `belongs_to :taggable, polymorphic: true, counter_cache:
/// :tags_count` left optional: `tags(:misc).taggings.create` stores a row with no taggable yet,
/// and a later `<<` / `tagging=` fills the pair. A `SpecialPost` is stored as `Post`.
#[model(table = "taggings")]
pub struct AhOptTagging {
    pub id: Id<AhOptTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<i32>,
    #[morph_to(crate::ar::assoc::t3::SpecialPost = "Post", counter_cache = tags_count)]
    pub taggable: Option<AhOptTaggable>,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(AhOptTagging);

impl crate::ser::Ser for AhOptTaggableRecord {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::SpecialPost(p) => p.ser(),
        }
    }
}

// ---- nested_through_associations_test.rb: `has_many :through` over an STI link ---------------

/// The class names stored in `comments.type`.
#[db_enum]
pub enum StiAhCommentKind {
    #[stored("Comment")]
    Comment,
    #[stored("SpecialComment")]
    SpecialComment,
    #[stored("SubSpecialComment")]
    SubSpecialComment,
}

fn live_special(q: Query<AhSpecialComment>) -> Query<AhSpecialComment> {
    q.filter(AhSpecialComment::deleted_at.is_null())
}

/// `Post`: `has_many :special_comments`, `:special_comments_ratings` (through them, source
/// `:ratings`) and `:special_comments_ratings_taggings` (through those, source `:taggings`).
#[model(table = "posts")]
#[has_many(special_comments: AhSpecialComment, foreign_key = post_id)]
#[has_many(special_comments_ratings: AhRating, through = special_comments, source = ratings)]
#[has_many(special_comments_ratings_taggings: AhTagging, through = special_comments_ratings, source = taggings)]
pub struct AhPost {
    pub id: Id<AhPost>,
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
crate::ser_model!(AhPost);

/// `Comment`: the STI base of `SpecialComment`.
#[model(table = "comments", sti(column = type_))]
pub struct AhComment {
    pub id: Id<AhComment>,
    pub post_id: Id<AhPost>,
    #[column(name = "type")]
    pub type_: Option<StiAhCommentKind>,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(AhComment);

/// `SpecialComment < Comment`: `default_scope { where(deleted_at: nil) }`, `has_many :ratings`;
/// `SubSpecialComment < SpecialComment` is a descendant.
#[model(
    table = "comments",
    default_scope = live_special,
    sti(column = type_, kinds = [StiAhCommentKind::SpecialComment, StiAhCommentKind::SubSpecialComment], within = [AhComment])
)]
#[has_many(ratings: AhRating, foreign_key = comment_id)]
pub struct AhSpecialComment {
    pub id: Id<AhSpecialComment>,
    pub post_id: Id<AhPost>,
    #[column(name = "type")]
    pub type_: StiAhCommentKind,
    pub deleted_at: Option<NaiveDateTime>,
}
crate::ser_model!(AhSpecialComment);

/// `Rating`: `has_many :taggings, as: :taggable`.
#[model(table = "ratings")]
#[has_many(taggings: AhTagging, as = taggable)]
pub struct AhRating {
    pub id: Id<AhRating>,
    pub comment_id: Option<i32>,
    pub value: Option<i32>,
}
crate::ser_model!(AhRating);

/// `Tagging`: `belongs_to :taggable, polymorphic: true`, closed over the two classes the fixtures
/// tag.
#[model(table = "taggings")]
pub struct AhTagging {
    pub id: Id<AhTagging>,
    pub tag_id: Option<i32>,
    pub super_tag_id: Option<i32>,
    #[morph_to(AhPost = "Post", AhRating = "Rating")]
    pub taggable: AhTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(AhTagging);
