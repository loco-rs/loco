//! Unit R3 (D173): models of the scoping and relation-composition ports.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Comment` with `has_many :children, class_name: "Comment"` (`comment.rb`).
#[model(table = "comments")]
#[has_many(children: RComment, foreign_key = parent_id)]
pub struct RComment {
    pub id: Id<RComment>,
    pub post_id: Option<i64>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<Id<RComment>>,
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
crate::ser_model!(RComment);

loco_orm::alias!(
    /// Rails' `children`: the comments table read as the children of a comment.
    pub Children = RComment as "children"
);

/// `Author` with `has_one :reading_listing, -> { reading }, class_name: "Book", foreign_key: :last_read`
/// and the `unread_listing` twin (`author.rb`): the enum column is the key.
#[model(table = "authors")]
#[has_one(reading_listing: RBook, foreign_key = last_read, scope = |q| q.filter(RBook::last_read.eq(Id::new(2))))]
#[has_one(unread_listing: RBook, foreign_key = last_read, scope = |q| q.filter(RBook::last_read.eq(Id::new(0))))]
pub struct RAuthor {
    pub id: Id<RAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(RAuthor);

/// `Book` (`book.rb`): `enum :last_read, { unread: 0, reading: 2, read: 3 }`, here the key an
/// author's listing hangs on.
#[model(table = "books")]
pub struct RBook {
    pub id: Id<RBook, i32>,
    pub author_id: Option<i64>,
    pub name: Option<String>,
    #[column(default)]
    pub last_read: Option<Id<RAuthor>>,
}
