//! Unit RQ (D196): models of the `relation/delete_all_test`, `excluding_test`,
//! `relation/field_ordered_values_test` and `relation/with_test` ports.
#![allow(missing_docs)]

use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::{json, Value};

/// `Author` (`author.rb`): `has_many :posts`.
#[model(table_name = "authors")]
#[has_many(posts: RqPost, foreign_key = author_id)]
pub struct RqAuthor {
    pub id: Id<RqAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(RqAuthor);

/// `Post` (`post.rb`): `belongs_to :author`, `has_many :comments`.
#[model(table_name = "posts")]
#[belongs_to(author: RqAuthor)]
#[has_many(comments: RqComment, foreign_key = post_id)]
pub struct RqPost {
    pub id: Id<RqPost>,
    pub author_id: Option<Id<RqAuthor>>,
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
/// Rails reads a row as the class its `type` names (`SpecialPost`), `Post` without one; the
/// oracle sorts an unordered list by that name too.
impl Ser for RqPost {
    fn ser(&self) -> Value {
        let mut value = crate::ser::record(self);
        value["__record"] = json!(self.type_.clone().unwrap_or_else(|| "Post".to_owned()));
        value
    }
}

/// `Comment` (`comment.rb`): `belongs_to :post`.
#[model(table_name = "comments")]
#[belongs_to(post: RqPost)]
pub struct RqComment {
    pub id: Id<RqComment>,
    pub post_id: Id<RqPost>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<i32>,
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
/// Rails reads a row as the class its `type` names (`SpecialPost`), `Comment` without one; the
/// oracle sorts an unordered list by that name too.
impl Ser for RqComment {
    fn ser(&self) -> Value {
        let mut value = crate::ser::record(self);
        value["__record"] = json!(self.type_.clone().unwrap_or_else(|| "Comment".to_owned()));
        value
    }
}

/// `Pet` (`pet.rb`), keyed on `pet_id`: `has_many :toys`.
#[model(table_name = "pets")]
#[has_many(toys: RqToy, foreign_key = pet_id)]
pub struct RqPet {
    #[primary_key]
    pub pet_id: Id<RqPet>,
    pub name: Option<String>,
    pub owner_id: Option<i64>,
    #[column(name = "integer")]
    pub integer_: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(RqPet);

/// `Toy` (`toy.rb`), keyed on `toy_id`: `belongs_to :pet`.
#[model(table_name = "toys")]
#[belongs_to(pet: RqPet, foreign_key = pet_id)]
pub struct RqToy {
    #[primary_key]
    pub toy_id: Id<RqToy>,
    pub name: Option<String>,
    pub pet_id: Option<Id<RqPet>>,
    #[column(name = "integer")]
    pub integer_: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(RqToy);

/// `Cpk::Order` (`cpk/order.rb`): keyed by `(shop_id, id)`. `has_many :order_agreements` is not
/// built over a composite key (D187): the join is written out (`join_on`).
#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
pub struct RqCpkOrder {
    pub shop_id: i32,
    pub id: i64,
    pub status: Option<String>,
    #[column(default)]
    pub books_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: NaiveDateTime,
    #[timestamp(none)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(RqCpkOrder);

/// `Cpk::OrderAgreement`: `belongs_to :order`.
#[model(table_name = "cpk_order_agreements")]
pub struct RqOrderAgreement {
    pub id: Id<RqOrderAgreement>,
    pub order_id: Option<i64>,
    pub signature: Option<String>,
}
crate::ser_model!(RqOrderAgreement);

/// `Book.status` (`enum :status, [:proposed, :written, :published]`).
#[db_enum(int)]
pub enum RqStatus {
    Proposed = 0,
    Written = 1,
    Published = 2,
}

impl RqStatus {
    /// The Rails name of the value.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Written => "written",
            Self::Published => "published",
        }
    }

    /// `Book.statuses[name]`: the stored integer.
    #[must_use]
    pub const fn value(self) -> i32 {
        match self {
            Self::Proposed => 0,
            Self::Written => 1,
            Self::Published => 2,
        }
    }
}

impl Ser for RqStatus {
    fn ser(&self) -> Value {
        json!(self.name())
    }
}

/// `Book` (`book.rb`), every column of its table.
#[model(table_name = "books")]
pub struct RqBook {
    pub id: Id<RqBook, i32>,
    pub author_id: Option<i64>,
    pub format: Option<String>,
    pub format_record_id: Option<i32>,
    pub format_record_type: Option<String>,
    pub name: Option<String>,
    #[column(default)]
    pub status: Option<RqStatus>,
    #[column(default)]
    pub last_read: Option<crate::int_enums::LastRead>,
    pub nullable_status: Option<i32>,
    #[column(default)]
    pub language: Option<i32>,
    #[column(default)]
    pub author_visibility: Option<i32>,
    #[column(default)]
    pub illustrator_visibility: Option<i32>,
    #[column(default)]
    pub font_size: Option<i32>,
    #[column(default)]
    pub difficulty: Option<i32>,
    pub rating: Option<f64>,
    #[column(default)]
    pub cover: Option<String>,
    #[column(default)]
    pub symbol_status: Option<String>,
    pub isbn: Option<String>,
    pub external_id: Option<String>,
    pub original_name: Option<String>,
    pub published_on: Option<NaiveDateTime>,
    pub boolean_status: Option<bool>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<Date>,
}
crate::ser_model!(RqBook);

/// `Book.with(cte_books: Book.select(:id, format: :book_format))`: the common table
/// `cte_books (id, book_format)`.
#[model(table_name = "cte_books")]
pub struct RqCteBook {
    #[primary_key]
    pub id: Id<RqBook, i32>,
    pub book_format: Option<String>,
}

// ---- `relation/with_test.rb`: the common tables its `with(name: relation)` calls name -------

/// The columns a common table over `posts` carries here: `id` and the two counters the test
/// filters on (Rails' CTEs are `SELECT posts.*`; the unread columns are not needed).
macro_rules! post_cte {
    ($($(#[$doc:meta])* $name:ident = $table:literal;)+) => {$(
        $(#[$doc])*
        #[model(table_name = $table)]
        pub struct $name {
            #[primary_key]
            pub id: Id<RqPost>,
            pub tags_count: Option<i32>,
            pub legacy_comments_count: Option<i32>,
        }
    )+};
}

post_cte! {
    /// `posts_with_comments`: `Post.where("legacy_comments_count > 0")`.
    RqPostsWithComments = "posts_with_comments";
    /// `posts_with_tags`: `Post.where("tags_count > 0")`.
    RqPostsWithTags = "posts_with_tags";
    /// `one_more_posts_with_tags`.
    RqOneMoreWithTags = "one_more_posts_with_tags";
    /// `posts_with_tags_and_truthy`: `SELECT * FROM posts_with_tags WHERE 1=1`.
    RqPostsWithTagsAndTruthy = "posts_with_tags_and_truthy";
    /// `posts_with_tags_and_comments`.
    RqPostsWithTagsAndComments = "posts_with_tags_and_comments";
    /// `posts_with_tags_and_multiple_comments`.
    RqPostsWithTagsAndMultipleComments = "posts_with_tags_and_multiple_comments";
    /// `posts_with_special_type_or_tags_or_comments`: three selects, `UNION ALL`.
    RqPostsSpecialOrTagsOrComments = "posts_with_special_type_or_tags_or_comments";
}

/// `commented_posts`: `Comment.select(:post_id).distinct`.
#[model(table_name = "commented_posts")]
pub struct RqCommentedPosts {
    #[primary_key]
    pub post_id: Id<RqPost>,
}

/// `Company` (`company.rb`): `firm_id` points at a `Company`.
#[model(table_name = "companies")]
pub struct RqCompany {
    pub id: Id<RqCompany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<RqCompany>>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(RqCompany);

/// `top_companies_and_children`: the companies with no firm, and their children.
#[model(table_name = "top_companies_and_children")]
pub struct RqTopCompaniesAndChildren {
    #[primary_key]
    pub id: Id<RqCompany>,
    pub firm_id: Option<Id<RqCompany>>,
}

impl RqPost {
    /// `scope :with_tags_cte, -> { with(posts_with_tags: where("tags_count > 0")).from("posts_with_tags AS posts") }`.
    #[must_use]
    pub fn with_tags_cte() -> Query<RqPostsWithTags, RqPostsWithTags, ()> {
        Query::<RqPostsWithTags>::cte(Self::filter(Self::tags_count.gt(0)).select((
            Self::id,
            Self::tags_count,
            Self::legacy_comments_count,
        )))
    }
}

/// A read-back Rails does not record (the rows a `delete_all` left): the port compares it with
/// what the test computed before the write. A mismatch panics with both sides.
///
/// # Panics
/// When `got` differs from `want`.
#[track_caller]
pub fn expect_eq<T: std::fmt::Debug + PartialEq>(what: &str, got: &T, want: &T) {
    assert!(got == want, "{what}: got {got:?}, want {want:?}");
}

/// The rows left after a bulk delete: every one of `before` except `gone`, and `gone` not empty
/// (Rails asserts the relation `exists?` first).
///
/// # Panics
/// When `after` is not `before` without `gone`, or `gone` is empty.
#[track_caller]
pub fn expect_survivors<T: std::fmt::Debug + PartialEq + Clone>(
    after: &[T],
    before: &[T],
    gone: &[T],
) {
    let left: Vec<T> = before
        .iter()
        .filter(|x| !gone.contains(x))
        .cloned()
        .collect();
    assert!(!gone.is_empty(), "the relation selected no row");
    assert!(
        after == left.as_slice(),
        "survivors: got {after:?}, want {left:?}"
    );
}
