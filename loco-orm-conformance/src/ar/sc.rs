//! Unit SC (D193): the models the `default_scoping_test`, `relation_scoping_test` and
//! `inverse_associations_test` remainders need that the shared models do not cover.
#![allow(missing_docs)]

use loco_orm::prelude::*;

use crate::ar::assoc::z1::{Category, Comment};

// ---- default scoping -----------------------------------------------------------------------

/// `SpecialPostWithDefaultScope`: `default_scope { where(id: [1, 5, 6]) }` over `posts`, its
/// inheritance column disabled.
#[model(table = "posts", default_scope = ids_one_five_six)]
pub struct SpecialPostWithDefaultScope {
    pub id: Id<SpecialPostWithDefaultScope>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(SpecialPostWithDefaultScope);

fn ids_one_five_six(q: Query<SpecialPostWithDefaultScope>) -> Query<SpecialPostWithDefaultScope> {
    q.filter(SpecialPostWithDefaultScope::id.in_list([Id::new(1), Id::new(5), Id::new(6)]))
}

/// `Comment` with `belongs_to :special_post_with_default_scope, foreign_key: :post_id`.
#[model(table = "comments")]
#[belongs_to(special_post_with_default_scope: SpecialPostWithDefaultScope, foreign_key = post_id)]
pub struct ScComment {
    pub id: Id<ScComment>,
    pub post_id: Id<SpecialPostWithDefaultScope>,
    pub body: String,
}
crate::ser_model!(ScComment);

/// `ThreadsafeDeveloper`: `def self.default_scope; ..; limit(1); end`.
#[model(table = "developers", default_scope = limit_one)]
pub struct ThreadsafeDeveloper {
    pub id: Id<ThreadsafeDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
crate::ser_model!(ThreadsafeDeveloper);

fn limit_one(q: Query<ThreadsafeDeveloper>) -> Query<ThreadsafeDeveloper> {
    q.limit(1)
}

// ---- relation scoping ----------------------------------------------------------------------

impl Comment {
    /// `def self.what_are_you; "a comment..."; end`.
    #[must_use]
    pub const fn what_are_you() -> &'static str {
        "a comment..."
    }

    /// `def self.search_by_type(q); where("#{QUOTED_TYPE} = ?", q); end`.
    #[must_use]
    pub fn search_by_type(q: &str) -> Query<Self> {
        Self::filter(Self::type_.eq(q))
    }
}

/// The class methods of `Comment`, forwarded through a relation of comments
/// (`@welcome.comments.what_are_you`).
pub trait CommentRelation: Sized {
    fn what_are_you(&self) -> &'static str;
    #[must_use]
    fn search_by_type(self, q: &str) -> Self;
}

impl CommentRelation for Query<Comment> {
    fn what_are_you(&self) -> &'static str {
        Comment::what_are_you()
    }

    fn search_by_type(self, q: &str) -> Self {
        self.filter(Comment::type_.eq(q))
    }
}

impl Category {
    /// `def self.what_are_you; "a category..."; end`.
    #[must_use]
    pub const fn what_are_you() -> &'static str {
        "a category..."
    }
}

/// The class methods of `Category`, forwarded through a relation of categories.
pub trait CategoryRelation {
    fn what_are_you(&self) -> &'static str;
}

impl CategoryRelation for Query<Category> {
    fn what_are_you(&self) -> &'static str {
        Category::what_are_you()
    }
}

loco_orm::alias!(
    /// Rails' `posts_comments`: the table of `Post` joined a second time through its comments.
    pub PostsComments = crate::ar::assoc::t3::Post as "posts_comments"
);
