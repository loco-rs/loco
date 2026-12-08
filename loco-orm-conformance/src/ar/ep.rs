//! Unit EP (D248): models of the eager/preload rows.
//!
//! - `EpAuthor` / `EpPost`: `Author#posts_with_signature` and `#posts_mentioning_author`, the
//!   instance-dependent scopes (`->(record) { where(..) }`) a preload reads once per owner.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` (`authors`) with its two owner-dependent relations.
#[model(table = "authors")]
#[has_many(posts_with_signature: EpPost, foreign_key = author_id,
    scope_with = |q, author| q.filter(EpPost::title.like(format!("%by {}%", author.name.to_lowercase()))))]
#[has_many(posts_mentioning_author: EpPost, foreign_key = author_id,
    scope_with = |q, author| q.filter(EpPost::body.like(format!("%{}%", author.name.to_lowercase()))))]
pub struct EpAuthor {
    pub id: Id<EpAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(EpAuthor);

/// `Post` (`posts`).
#[model(table = "posts")]
#[belongs_to(author: EpAuthor)]
#[has_many(comments: EpComment, foreign_key = post_id)]
pub struct EpPost {
    pub id: Id<EpPost>,
    pub author_id: Option<Id<EpAuthor>>,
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
crate::ser_model!(EpPost);

/// `Comment` (`comments`).
#[model(table = "comments")]
#[belongs_to(post: EpPost)]
#[has_many(ratings: EpRating, foreign_key = comment_id)]
pub struct EpComment {
    pub id: Id<EpComment>,
    pub post_id: Id<EpPost>,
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
crate::ser_model!(EpComment);

/// `Club` (`clubs`): `has_many :memberships`, `has_one :membership`.
#[model(table = "clubs")]
#[has_many(memberships: EpMembership, foreign_key = club_id)]
#[has_one(membership: EpMembership, foreign_key = club_id)]
pub struct EpClub {
    pub id: Id<EpClub>,
    pub name: Option<String>,
    pub category_id: Option<i64>,
}
crate::ser_model!(EpClub);

/// `Membership` (`memberships`).
#[model(table = "memberships")]
#[belongs_to(club: EpClub, foreign_key = club_id)]
pub struct EpMembership {
    pub id: Id<EpMembership>,
    pub joined_on: Option<NaiveDateTime>,
    pub club_id: Option<Id<EpClub>>,
    pub member_id: Option<i64>,
    #[column(default)]
    pub favorite: Option<bool>,
    #[column(name = "type")]
    pub type_: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(EpMembership);

loco_orm::alias!(
    /// Rails' `posts_comments`: the second read of `posts` in `joins(comments: :post)`.
    pub EpPostsComments = EpPost as "posts_comments"
);

/// `Postesque` (`postesques`): `belongs_to :author, foreign_key: :author_name, primary_key: :name`.
#[model(table = "postesques")]
#[belongs_to(author: EpAuthor, foreign_key = author_name, primary_key = name)]
pub struct EpPostesque {
    pub id: Id<EpPostesque>,
    pub author_name: Option<String>,
    pub author_id: Option<String>,
}
crate::ser_model!(EpPostesque);

/// `Category` (`categories`): `has_and_belongs_to_many :posts`.
#[model(table = "categories")]
#[has_and_belongs_to_many(posts: EpPost, join_table = "categories_posts", foreign_key = "category_id", association_foreign_key = "post_id")]
pub struct EpCategory {
    pub id: Id<EpCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(EpCategory);

/// `Rating` (`ratings`).
#[model(table = "ratings")]
#[belongs_to(comment: EpComment)]
pub struct EpRating {
    pub id: Id<EpRating>,
    pub comment_id: Option<Id<EpComment>>,
    pub value: Option<i32>,
}
crate::ser_model!(EpRating);
