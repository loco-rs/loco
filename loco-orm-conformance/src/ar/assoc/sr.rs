//! Unit SR (D393 addendum): models of the grouped second-level preload rows
//! (`PreloaderTest#test_preload_groups_queries_with_same_*_at_second_level`).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author` (`author.rb`): `has_many :thinking_posts` and `:welcome_posts`, two scopes over
/// `posts` that differ in the title they read.
#[model(table = "authors")]
#[has_many(thinking_posts: SrPost, foreign_key = author_id, scope = |q| q.filter(SrPost::title.eq("So I was thinking")))]
#[has_many(welcome_posts: SrPost, foreign_key = author_id, scope = |q| q.filter(SrPost::title.eq("Welcome to the weblog")))]
pub struct SrAuthor {
    pub id: Id<SrAuthor>,
    pub name: String,
}
crate::ser_model!(SrAuthor);

/// `Post` (`post.rb`): `has_many :comments` and `has_many :comments_with_extending, extend: ..`
/// (the same statement as `comments`).
#[model(table = "posts")]
#[belongs_to(author: SrAuthor)]
#[has_many(comments: SrComment, foreign_key = post_id)]
#[has_many(comments_with_extending: SrComment, foreign_key = post_id)]
pub struct SrPost {
    pub id: Id<SrPost>,
    pub author_id: Option<Id<SrAuthor>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(SrPost);

#[model(table = "comments")]
#[belongs_to(post: SrPost)]
pub struct SrComment {
    pub id: Id<SrComment>,
    pub post_id: Id<SrPost>,
    pub body: String,
}
crate::ser_model!(SrComment);
