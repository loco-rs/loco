//! Unit R3 (D173): models of the scoping and relation-composition ports.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Comment` with `has_many :children, class_name: "Comment"` (`comment.rb`).
#[model(table_name = "comments")]
#[has_many(children: RComment, foreign_key = parent_id)]
#[belongs_to(post: RPost)]
pub struct RComment {
    pub id: Id<RComment>,
    pub post_id: Option<Id<RPost>>,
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
impl crate::ser::Ser for RComment {
    /// `enum :label, [:default, :child]`: Rails records the name, the column holds the index.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the value is a small non-negative test count or fixture number; the cast cannot truncate on any target the suite runs on"
    )]
    #[allow(
        clippy::cast_sign_loss,
        reason = "the value is a small non-negative test count or fixture number"
    )]
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        if let Some(label) = v["attributes"]["label"].as_i64() {
            v["attributes"]["label"] = serde_json::json!(["default", "child"][label as usize]);
        }
        v
    }
}

loco_orm::alias!(
    /// Rails' `children`: the comments table read as the children of a comment.
    pub Children = RComment as "children"
);

/// `Author` with `has_one :reading_listing, -> { reading }, class_name: "Book", foreign_key: :last_read`
/// and the `unread_listing` twin (`author.rb`): the enum column is the key.
#[model(table_name = "authors")]
#[has_one(reading_listing: RBook, foreign_key = last_read, scope = |q| q.filter(RBook::last_read.eq(Id::new(2))))]
#[has_one(unread_listing: RBook, foreign_key = last_read, scope = |q| q.filter(RBook::last_read.eq(Id::new(0))))]
#[has_many(posts: RPost, foreign_key = author_id)]
#[has_many(top_posts: RPost, foreign_key = author_id, scope = |q| q.order(RPost::id.asc()))]
#[has_many(other_top_posts: RPost, foreign_key = author_id, scope = |q| q.order(RPost::id.asc()))]
#[has_many(comments: RComment, through = posts, source = comments)]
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
#[model(table_name = "books")]
pub struct RBook {
    pub id: Id<RBook, i32>,
    pub author_id: Option<i64>,
    pub name: Option<String>,
    #[column(default)]
    pub last_read: Option<Id<RAuthor>>,
}

/// `Post` (`post.rb`) with `has_many :comments`, `has_one :last_comment, -> { order("id desc") }`
/// and `belongs_to :author`.
#[model(table_name = "posts")]
#[belongs_to(author: RAuthor)]
#[has_many(comments: RComment, foreign_key = post_id)]
#[has_one(last_comment: RComment, foreign_key = post_id, scope = |q| q.order(RComment::id.desc()))]
#[has_and_belongs_to_many(categories: crate::ar::assoc::s1::Category, join_table = "categories_posts", foreign_key = "post_id", association_foreign_key = "category_id")]
pub struct RPost {
    pub id: Id<RPost>,
    pub author_id: Option<Id<RAuthor>>,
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
crate::ser_model!(RPost);

impl RPost {
    /// `scope :containing_the_letter_a, -> { where("body LIKE '%a%'") }`.
    #[must_use]
    pub fn containing_the_letter_a(q: Query<Self>) -> Query<Self> {
        q.filter(Self::body.ilike("%a%"))
    }

    /// `scope :ranked_by_comments, -> { order(table[:comments_count].desc) }`.
    #[must_use]
    pub fn ranked_by_comments(q: Query<Self>) -> Query<Self> {
        q.order(Self::legacy_comments_count.desc())
    }

    /// `scope :limit_by, lambda { |l| limit(l) }`.
    #[must_use]
    pub const fn limit_by(q: Query<Self>, l: u64) -> Query<Self> {
        q.limit(l)
    }
}

/// `Lion < AbstractAnimal`: `default_scope { where(is_vegetarian: false) }` of the abstract
/// base, here the one shared scope function (`lion.rb`).
#[model(table_name = "lions", default_scope = lion_scope)]
pub struct RLion {
    pub id: Id<RLion>,
    pub gender: Option<i32>,
    #[column(default)]
    pub is_vegetarian: Option<bool>,
}
crate::ser_model!(RLion);

fn lion_scope(q: Query<RLion>) -> Query<RLion> {
    q.filter(RLion::is_vegetarian.eq(false))
}

impl RLion {
    /// `scope :female, -> { where(gender: 0) }` (`enum :gender, { female: 0, male: 1 }`).
    #[must_use]
    pub fn female() -> Query<Self> {
        Self::query().filter(Self::gender.eq(0))
    }
}

/// `Topic` (`topic.rb`) with `serialize :content`: the column holds the YAML text, and the
/// recorded record shows the decoded value (a plain scalar).
#[model(table_name = "topics")]
pub struct RTopic {
    pub id: Id<RTopic>,
    #[column(max_len = 250)]
    pub title: Option<String>,
    pub author_name: Option<String>,
    pub author_email_address: Option<String>,
    pub written_on: Option<NaiveDateTime>,
    pub bonus_time: Option<Time>,
    pub last_read: Option<Date>,
    pub content: Option<String>,
    pub important: Option<String>,
    pub binary_content: Option<Vec<u8>>,
    #[column(default)]
    pub approved: Option<bool>,
    #[column(default)]
    pub replies_count: Option<i32>,
    #[column(default)]
    pub unique_replies_count: Option<i32>,
    pub parent_id: Option<i32>,
    pub parent_title: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(name = "group")]
    pub group_: Option<String>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}

impl crate::ser::Ser for RTopic {
    /// The YAML coder of `serialize :content` for a scalar: `--- Omakase\n...\n` is `Omakase`.
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        if let Some(text) = v["attributes"]["content"].as_str() {
            let body = text.strip_prefix("--- ").unwrap_or(text);
            let body = body
                .strip_suffix("\n...\n")
                .or_else(|| body.strip_suffix('\n'))
                .unwrap_or(body);
            v["attributes"]["content"] = serde_json::json!(body);
        }
        v
    }
}
