//! Unit IN (D451): `Author`'s preconfigured-includes associations.
//!
//! Rails spells `has_many :posts_with_categories, -> { includes(:categories) }, class_name: "Post"`
//! with an `includes` in the association's scope. Here the same table is a second model whose
//! default load list is those relations (`#[model(default_load = [..])]`, D246), and `related`
//! reads it with that list: the loaded rows answer `categories()` / `comments()` without a query.
#![allow(missing_docs)]

use crate::ar::assoc::s1::Category;
use loco_orm::prelude::*;

/// `Author` (`author.rb`): the two preconfigured-includes associations.
#[model(table_name = "authors")]
#[has_many(posts_with_categories: InPostWithCategories, foreign_key = author_id)]
#[has_many(posts_with_comments_and_categories: InPostWithCommentsAndCategories, foreign_key = author_id, scope = |q| q.order(InPostWithCommentsAndCategories::id))]
#[has_many(posts_with_extension_and_instance: InPostByTitle, foreign_key = author_id, scope_with = |q, _author| q.order(InPostByTitle::title))]
pub struct InAuthor {
    pub id: Id<InAuthor>,
    pub name: String,
}
crate::ser_model!(InAuthor);

/// `Post` with `has_and_belongs_to_many :categories`, read with `includes(:categories)`.
#[model(table_name = "posts", default_load = [categories])]
#[has_and_belongs_to_many(categories: Category, join_table = "categories_posts", foreign_key = "post_id", association_foreign_key = "category_id")]
pub struct InPostWithCategories {
    pub id: Id<InPostWithCategories>,
    pub author_id: Option<Id<InAuthor>>,
    pub title: String,
}
crate::ser_model!(InPostWithCategories);

/// `Post` of `has_many :posts_with_extension_and_instance, ->(record) { order(:title) }` (`author.rb`):
/// the scope takes the owner (it ignores it), so a preload reads it once per owner.
#[model(table_name = "posts")]
pub struct InPostByTitle {
    pub id: Id<InPostByTitle>,
    pub author_id: Option<Id<InAuthor>>,
    pub title: String,
}
crate::ser_model!(InPostByTitle);

/// `Comment` (`comment.rb`) of a post read with its comments.
#[model(table_name = "comments")]
pub struct InComment {
    pub id: Id<InComment>,
    pub post_id: Id<InPostWithCommentsAndCategories>,
    pub body: String,
}
crate::ser_model!(InComment);

/// `Post` read with `includes(:comments, :categories)`.
#[model(table_name = "posts", default_load = [comments, categories])]
#[has_many(comments: InComment, foreign_key = post_id)]
#[has_and_belongs_to_many(categories: Category, join_table = "categories_posts", foreign_key = "post_id", association_foreign_key = "category_id")]
pub struct InPostWithCommentsAndCategories {
    pub id: Id<InPostWithCommentsAndCategories>,
    pub author_id: Option<Id<InAuthor>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(InPostWithCommentsAndCategories);

// ---- relations_test.rb:737 `test_preloading_with_associations_default_scopes_and_merges` ----------

/// `Reader` of a `PostWithPreloadDefaultScope` (`reader.rb`).
#[model(table_name = "readers")]
pub struct InReader {
    pub id: Id<InReader>,
    pub post_id: i32,
    pub person_id: i32,
    #[column(default)]
    pub skimmer: Option<bool>,
    pub first_post_id: Option<i32>,
}
crate::ser_model!(InReader);

/// `PostWithPreloadDefaultScope`: `has_many :readers, foreign_key: "post_id"` and
/// `default_scope { preload(:readers) }`.
#[model(table_name = "posts", default_load = [readers])]
#[has_many(readers: InReader, foreign_key = post_id)]
pub struct PostWithPreloadDefaultScope {
    pub id: Id<PostWithPreloadDefaultScope>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithPreloadDefaultScope);

/// `PostWithIncludesDefaultScope`: the same with `default_scope { includes(:readers) }`.
#[model(table_name = "posts", default_load = [readers])]
#[has_many(readers: InReader, foreign_key = post_id)]
pub struct PostWithIncludesDefaultScope {
    pub id: Id<PostWithIncludesDefaultScope>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithIncludesDefaultScope);

/// `def extension_method; end`, the block of `has_many :posts_with_extension_and_instance` (`author.rb`).
pub trait PostsExtension {
    fn extension_method(&self) {}
}
impl PostsExtension for loco_orm::Query<InPostByTitle, InPostByTitle, ()> {}
