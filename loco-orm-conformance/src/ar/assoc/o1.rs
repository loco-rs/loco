//! Unit O1 (D182): the models of `has_many_through_associations_test.rb`'s
//! `test_preload_with_nested_association`: `Post has_many :author_favorites_with_scope,
//! through: :author, class_name: "AuthorFavoriteWithScope", source: "author_favorites"`.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Author`: `has_many :author_favorites` (the `AuthorFavoriteWithScope` class: a default order).
#[model(table_name = "authors")]
#[has_many(author_favorites: AuthorFavorite, foreign_key = author_id, scope = |q| q.order(AuthorFavorite::id))]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}
crate::ser_model!(Author);

/// `AuthorFavoriteWithScope` over `author_favorites`.
#[model(table_name = "author_favorites")]
pub struct AuthorFavorite {
    pub id: Id<AuthorFavorite>,
    pub author_id: Option<Id<Author>>,
}
crate::ser_model!(AuthorFavorite);

/// `Post`: `belongs_to :author`, `has_many :author_favorites_with_scope, through: :author`.
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(author_favorites_with_scope: AuthorFavorite, through = author, source = author_favorites)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
}
crate::ser_model!(Post);
