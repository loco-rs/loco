//! Unit DY (D240): models of the dirty-tracking remainders. `Person` here is the `people` row with
//! its lock version and managed timestamps, whole, so a record compares as Rails' does.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `class Person < ActiveRecord::Base` (`locking_test.rb`): every `people` column, locked on
/// `lock_version`, stamped `created_at` / `updated_at`.
#[model(table_name = "people")]
pub struct DyPerson {
    pub id: Id<DyPerson>,
    pub first_name: String,
    pub primary_contact_id: Option<i64>,
    pub gender: Option<String>,
    pub number1_fan_id: Option<i64>,
    #[lock_version]
    pub lock_version: i32,
    pub comments: Option<String>,
    #[column(default)]
    pub followers_count: Option<i32>,
    #[column(default)]
    pub friends_too_count: Option<i32>,
    pub best_friend_id: Option<i64>,
    pub best_friend_of_id: Option<i64>,
    #[column(default)]
    pub insures: i32,
    pub born_at: Option<NaiveDateTime>,
    #[column(default)]
    pub cars_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(DyPerson);

/// `class Developer` of `timestamp_test.rb`: `salary` and the two managed `updated` columns
/// (`legacy_updated_at`, `legacy_updated_on`).
#[model(table_name = "developers")]
pub struct DyDeveloper {
    pub id: Id<DyDeveloper>,
    pub salary: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(DyDeveloper);

/// `Sharded::Blog`: `sharded_blogs` keyed by an integer, as `sharded_comments.blog_id` is.
#[model(table_name = "sharded_blogs")]
pub struct DyBlog {
    pub id: i32,
    pub name: Option<String>,
}

/// `Sharded::Comment` (`reflection_test.rb`): `belongs_to :blog` over `blog_id` and `belongs_to
/// :blog_post` over `[:blog_id, :blog_post_id]` (the query constraints of the post).
#[model(table_name = "sharded_comments", primary_key = (blog_id, id))]
#[belongs_to(blog: DyBlog, foreign_key = blog_id)]
#[belongs_to(blog_post: crate::ar::cr::ShBlogPost, foreign_key = (blog_id, blog_post_id))]
pub struct DyComment {
    pub blog_id: i32,
    pub id: i64,
    pub body: Option<String>,
    pub blog_post_id: Option<i64>,
}

/// `ReplyWithTitleObject` (`uniqueness_validation_test.rb`): `validates_uniqueness_of :content,
/// scope: :title`, over the `topics` columns it names. `def title; ReplyTitle.new; end` is a
/// reader over the `title` column; the scope is the column's own value.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "topics")]
pub struct DyReply {
    pub id: Id<DyReply>,
    pub title: Option<String>,
    #[validate(uniqueness(scope = title))]
    pub content: Option<String>,
}

/// `class ReplyTitle; end` (`uniqueness_validation_test.rb:33`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplyTitle;

impl DyReply {
    /// `def title; ReplyTitle.new; end`, under its alias: `DyReply::title` is the column.
    #[must_use]
    pub const fn heading(&self) -> ReplyTitle {
        ReplyTitle
    }
}

/// `Topic` with `serialize :content, coder: JSON` (`calculations_test.rb:1010`): the column
/// holds a typed document.
#[model(table_name = "topics")]
pub struct DyDocumentTopic {
    pub id: Id<DyDocumentTopic>,
    pub content: Option<Json<std::collections::BTreeMap<String, String>>>,
}

loco_orm::alias!(
    /// Rails' `companies_clients`: the firm a client's `firm_with_basic_id` reaches, read from
    /// the table the client itself is.
    pub DyFirmCompany = crate::ar::assoc::Company as "firms_companies"
);

/// `Node` of `node.rb` for the `belongs_to :parent` change-tracking rows (D434): the `nodes` row
/// with its self-referencing parent (the touch of the Rails model is not what those rows read).
#[model(table_name = "nodes")]
#[belongs_to(parent: DyNode, foreign_key = parent_id)]
pub struct DyNode {
    pub id: Id<DyNode>,
    pub tree_id: Option<i32>,
    pub parent_id: Option<Id<DyNode>>,
    pub name: Option<String>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(DyNode);
