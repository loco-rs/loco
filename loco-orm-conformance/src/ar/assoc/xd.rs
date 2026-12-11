//! Unit XD models for the preload-grouping rows of `associations_test.rb`
//! (`test_preload_can_group_multi_level_ping_pong_through`): `Author#similar_posts`
//! (`-> { distinct }, through: :tags, source: :tagged_posts`), `Author#favorite_authors`
//! (`-> { order("name") }, through: :author_favorites`) and `Tagging.belongs_to :tag,
//! -> { includes(:tagging) }`, a relation scope that preloads.
#![allow(missing_docs)]

use super::f1::Comment;
use loco_orm::prelude::*;

#[model(table = "authors")]
#[belongs_to(author_address: XdAuthorAddress)]
#[has_many(posts: XdPost, foreign_key = author_id)]
#[has_many(tags: XdTag, through = posts, source = tags)]
#[has_many(similar_posts: XdPost, through = tags, source = tagged_posts, scope = |q| q.distinct())]
#[has_many(author_favorites: XdAuthorFavorite, foreign_key = author_id)]
#[has_many(
    favorite_authors: XdAuthor,
    through = author_favorites,
    source = favorite_author,
    scope = |q| q.order_by(XdAuthor::name)
)]
pub struct XdAuthor {
    pub id: Id<XdAuthor>,
    pub name: String,
    pub author_address_id: Option<Id<XdAuthorAddress>>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(XdAuthor);

/// `AuthorFavorite`: `belongs_to :author`, `belongs_to :favorite_author`.
#[model(table = "author_favorites")]
#[belongs_to(author: XdAuthor)]
#[belongs_to(favorite_author: XdAuthor, foreign_key = favorite_author_id)]
pub struct XdAuthorFavorite {
    pub id: Id<XdAuthorFavorite>,
    pub author_id: Option<Id<XdAuthor>>,
    pub favorite_author_id: Option<Id<XdAuthor>>,
}
crate::ser_model!(XdAuthorFavorite);

/// `Post`: `has_many :comments`, `:taggings, as: :taggable`, `:tags, through: :taggings`.
#[model(table = "posts")]
#[belongs_to(author: XdAuthor)]
#[belongs_to(author_with_address: XdAuthor, foreign_key = author_id, scope = |q| q.with(XdAuthor::author_address))]
#[belongs_to(author_with_the_letter_a: XdAuthor, foreign_key = author_id, scope = |q| q.filter(XdAuthor::name.contains("a")))]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(taggings: XdPostTagging, as = taggable)]
#[has_many(tags: XdTag, through = taggings, source = tag)]
pub struct XdPost {
    pub id: Id<XdPost>,
    pub author_id: Option<Id<XdAuthor>>,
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
crate::ser_model!(XdPost);

/// `Tag`: `has_many :taggings`, `has_one :tagging`, `has_many :tagged_posts, through: :taggings`.
#[model(table = "tags")]
#[has_many(taggings: XdPostTagging, foreign_key = tag_id)]
#[has_one(tagging: XdPostTagging, foreign_key = tag_id)]
#[has_many(tagged_posts: XdPost, through = taggings, source = taggable, source_type = XdPost)]
pub struct XdTag {
    pub id: Id<XdTag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(XdTag);

/// `Tagging`: `belongs_to :tag, -> { includes(:tagging) }`, `belongs_to :taggable, polymorphic: true`.
#[model(table = "taggings")]
#[belongs_to(tag: XdTag, scope = |q| q.with(XdTag::tagging))]
pub struct XdPostTagging {
    pub id: Id<XdPostTagging>,
    pub tag_id: Option<Id<XdTag>>,
    pub super_tag_id: Option<i32>,
    #[morph_to(XdPost = "Post")]
    pub taggable: XdTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XdPostTagging);

/// `AuthorAddress`.
#[model(table = "author_addresses")]
pub struct XdAuthorAddress {
    pub id: Id<XdAuthorAddress>,
}
crate::ser_model!(XdAuthorAddress);

/// `Postesque` (`postesques`): `author_id` is a `string` column that `belongs_to :author_with_address`
/// and `:author_with_the_letter_a` read as the author's integer id.
#[model(table = "postesques")]
#[belongs_to(author_with_address: XdAuthor, foreign_key = author_id)]
#[belongs_to(author_with_the_letter_a: XdAuthor, foreign_key = author_id)]
pub struct XdPostesque {
    pub id: Id<XdPostesque>,
    pub author_name: Option<String>,
    pub author_id: Option<String>,
}
crate::ser_model!(XdPostesque);

// ---- the same models with the inverse declared (`with_automatic_scope_inversing(tag_reflection,
// taggings_reflection)`, associations_test.rb:1204): `Tagging.tag` names `Tag.tagging` as its
// inverse, so the rows read for `tag` already hold what its scope preloads.

#[model(table = "authors")]
#[has_many(posts: XdPostI, foreign_key = author_id)]
#[has_many(tags: XdTagI, through = posts, source = tags)]
#[has_many(similar_posts: XdPostI, through = tags, source = tagged_posts, scope = |q| q.distinct())]
#[has_many(author_favorites: XdAuthorFavoriteI, foreign_key = author_id)]
#[has_many(
    favorite_authors: XdAuthorI,
    through = author_favorites,
    source = favorite_author,
    scope = |q| q.order_by(XdAuthorI::name)
)]
pub struct XdAuthorI {
    pub id: Id<XdAuthorI>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(XdAuthorI);

/// `AuthorFavorite`: `belongs_to :author`, `belongs_to :favorite_author`.
#[model(table = "author_favorites")]
#[belongs_to(author: XdAuthorI)]
#[belongs_to(favorite_author: XdAuthorI, foreign_key = favorite_author_id)]
pub struct XdAuthorFavoriteI {
    pub id: Id<XdAuthorFavoriteI>,
    pub author_id: Option<Id<XdAuthorI>>,
    pub favorite_author_id: Option<Id<XdAuthorI>>,
}
crate::ser_model!(XdAuthorFavoriteI);

/// `Post`: `has_many :comments`, `:taggings, as: :taggable`, `:tags, through: :taggings`.
#[model(table = "posts")]
#[belongs_to(author: XdAuthorI)]
#[has_many(comments: Comment, foreign_key = post_id)]
#[has_many(taggings: XdPostTaggingI, as = taggable)]
#[has_many(tags: XdTagI, through = taggings, source = tag)]
pub struct XdPostI {
    pub id: Id<XdPostI>,
    pub author_id: Option<Id<XdAuthorI>>,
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
crate::ser_model!(XdPostI);

/// `Tag`: `has_many :taggings`, `has_one :tagging`, `has_many :tagged_posts, through: :taggings`.
#[model(table = "tags")]
#[has_many(taggings: XdPostTaggingI, foreign_key = tag_id)]
#[has_one(tagging: XdPostTaggingI, foreign_key = tag_id)]
#[has_many(tagged_posts: XdPostI, through = taggings, source = taggable, source_type = XdPostI)]
pub struct XdTagI {
    pub id: Id<XdTagI>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(XdTagI);

/// `Tagging`: `belongs_to :tag, -> { includes(:tagging) }`, `belongs_to :taggable, polymorphic: true`.
#[model(table = "taggings")]
#[belongs_to(tag: XdTagI, scope = |q| q.with(XdTagI::tagging), inverse_of = tagging)]
pub struct XdPostTaggingI {
    pub id: Id<XdPostTaggingI>,
    pub tag_id: Option<Id<XdTagI>>,
    pub super_tag_id: Option<i32>,
    #[morph_to(XdPostI = "Post")]
    pub taggable: XdTaggableI,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(XdPostTaggingI);
