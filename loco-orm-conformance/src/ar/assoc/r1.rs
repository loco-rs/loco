//! Unit R1 (D118): the models of the relation-merge ports: `Author -> Post -> Comment ->
//! Rating`, each over its fixture table, with the associations the Rails tests chain through
//! `joins(..).merge(..)` (`relation_test.rb`, `left_outer_join_association_test.rb`).
//!
//! Only the columns a port reads are declared; a port that compares a whole record uses the
//! models of `ar::assoc`.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author`: `has_many :posts`.
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}
crate::ser_model!(Author);

/// `Post`: `belongs_to :author`, `has_many :comments`.
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(Post);

/// `Comment`: `belongs_to :post`, `has_many :ratings`.
#[model(table_name = "comments")]
#[belongs_to(post: Post)]
#[has_many(ratings: Rating, foreign_key = comment_id)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}
crate::ser_model!(Comment);

/// `Rating`: `belongs_to :comment`.
#[model(table_name = "ratings")]
#[belongs_to(comment: Comment)]
pub struct Rating {
    pub id: Id<Rating>,
    pub comment_id: Option<Id<Comment>>,
}
crate::ser_model!(Rating);
