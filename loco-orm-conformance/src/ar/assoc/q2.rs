//! Unit Q2 models (D119): the Rails models `query_cache_test.rb` and its `skip_query_cache!`
//! siblings touch, over the tables of the generated skeleton.
//!
//! `Post` and `Category` are `has_and_belongs_to_many` through `categories_posts`
//! (`post.rb:157`, `category.rb`).
use loco_orm::prelude::*;

/// `Post`: `has_and_belongs_to_many :categories` and `has_many :comments`.
#[model(table_name = "posts")]
#[has_and_belongs_to_many(categories: Category, join_table = "categories_posts")]
#[has_many(comments: Comment, foreign_key = post_id)]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(Post);

/// `Category`: `has_and_belongs_to_many :posts`.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(posts: Post, join_table = "categories_posts")]
pub struct Category {
    pub id: Id<Category>,
    pub name: String,
}
crate::ser_model!(Category);

/// `Comment`: `belongs_to :post`.
#[model(table_name = "comments")]
#[belongs_to(post: Post)]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Id<Post>,
    pub body: String,
}
crate::ser_model!(Comment);
