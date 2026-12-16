//! Unit Q6 (D180): models of the `finder_test` remainder.
//!
//! - `Subscriber` has a string primary key, `nick` (`self.primary_key = 'nick'`).
//! - `RepliesTopics` is the table `topics` read a second time under the name Rails gives the
//!   self-join of `Topic.joins(:replies)`.
#![allow(missing_docs)]

use super::t3::Reply;
use loco_orm::prelude::*;

/// `Subscriber`: `self.primary_key = 'nick'`.
#[model(table_name = "subscribers")]
pub struct Subscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
}
crate::ser_model!(Subscriber);

loco_orm::alias!(
    /// Rails' `replies_topics`: the replies table of `Topic.joins(:replies)`.
    pub RepliesTopics = Reply as "replies_topics"
);

// ---- developers -> comments -> ratings (`developer.rb`'s `ratings` through `comments`) ---------

/// `Developer`: `has_many :comments, -> { where(body: "I'm David") }`, `has_many :ratings, through: :comments`.
#[model(table_name = "developers")]
#[has_many(comments: DevComment, foreign_key = developer_id, scope = |q| q.filter(DevComment::body.eq("I'm David")))]
#[has_many(ratings: DevRating, through = comments, source = ratings)]
pub struct DevR {
    pub id: Id<DevR>,
    pub name: Option<String>,
}
crate::ser_model!(DevR);

/// `Comment`: `belongs_to :post`, `has_many :ratings`.
#[model(table_name = "comments")]
#[belongs_to(post: DevPost)]
#[has_many(ratings: DevRating, foreign_key = comment_id)]
pub struct DevComment {
    pub id: Id<DevComment>,
    pub post_id: Id<DevPost>,
    pub body: String,
    pub developer_id: Option<Id<DevR>>,
}
crate::ser_model!(DevComment);

/// `Rating`: `belongs_to :comment`.
#[model(table_name = "ratings")]
#[belongs_to(comment: DevComment)]
pub struct DevRating {
    pub id: Id<DevRating>,
    pub comment_id: Option<Id<DevComment>>,
}
crate::ser_model!(DevRating);

/// `Post`.
#[model(table_name = "posts")]
pub struct DevPost {
    pub id: Id<DevPost>,
    pub title: String,
}
crate::ser_model!(DevPost);

loco_orm::alias!(
    /// Rails' `comments_ratings`: the comments table joined a second time along `ratings.comment`.
    pub CommentsRatings = DevComment as "comments_ratings"
);
