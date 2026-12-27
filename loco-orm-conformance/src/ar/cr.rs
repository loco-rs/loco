//! Unit CR (D206): relations over a composite key. The `Cpk::*` and `Sharded::*` models of
//! `test/models/cpk` and `test/models/sharded`, with the composite foreign keys Rails infers
//! from `primary_key = [..]` / `query_constraints` written out: `foreign_key = (shop_id,
//! order_id)` maps onto the target's (or the owner's) key in key order. `query_constraints`
//! is declared as the model's `key = (..)`, the way `CkOrder` does (D187).
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Cpk::Author`: `has_many :books, dependent: :delete_all` over `cpk_books.author_id`.
#[model(table_name = "cpk_authors")]
#[has_many(books: CrBook, foreign_key = author_id, dependent = delete_all)]
pub struct CrAuthor {
    pub id: Id<CrAuthor>,
    pub name: Option<String>,
}
crate::ser_model!(CrAuthor);

/// `Cpk::Book`: keyed by `(author_id, id)`; `belongs_to :order, foreign_key: [:shop_id,
/// :order_id], counter_cache: true, touch: true`; `has_many :chapters, foreign_key:
/// [:author_id, :book_id]`.
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[belongs_to(order: CrOrder, foreign_key = (shop_id, order_id), counter_cache = books_count, touch, autosave, inverse_of = books)]
#[belongs_to(author: CrAuthor)]
#[has_many(chapters: CrChapter, foreign_key = (author_id, book_id), nested)]
pub struct CrBook {
    pub author_id: Id<CrAuthor>,
    pub id: i32,
    pub title: Option<String>,
    pub revision: Option<i32>,
    pub order_id: Option<i64>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(CrBook);

/// `Cpk::Chapter`: keyed by `(author_id, id)`; `belongs_to :book, foreign_key: [:author_id,
/// :book_id]`.
#[model(table_name = "cpk_chapters", primary_key = (author_id, id), params)]
#[belongs_to(book: CrBook, foreign_key = (author_id, book_id))]
pub struct CrChapter {
    pub author_id: Id<CrAuthor>,
    pub id: i32,
    pub book_id: Option<i32>,
    pub title: Option<String>,
}
crate::ser_model!(CrChapter);

/// `Cpk::Order`: keyed by `(shop_id, id)`; `has_many :books` / `has_one :book` over
/// `[:shop_id, :order_id]`, and the agreements that name the order by `id` alone.
#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
#[has_many(books: CrBook, foreign_key = (shop_id, order_id), counter_cache = books_count, inverse_of = order)]
#[has_one(book: CrBook, foreign_key = (shop_id, order_id))]
#[has_one(book_by_id: CrBook, foreign_key = order_id, primary_key = id)]
#[has_many(order_agreements: CrOrderAgreement, foreign_key = order_id, primary_key = id)]
#[has_many(order_tags: CrOrderTag, foreign_key = order_id, primary_key = id)]
pub struct CrOrder {
    pub shop_id: i32,
    #[column(default)]
    pub id: i64,
    pub status: Option<String>,
    #[column(default)]
    pub books_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(CrOrder);

/// `Cpk::OrderAgreement`: `belongs_to :order` by the order's `id` column only.
#[model(table_name = "cpk_order_agreements")]
#[belongs_to(order: CrOrder, primary_key = id)]
pub struct CrOrderAgreement {
    pub id: Id<CrOrderAgreement>,
    pub order_id: Option<i64>,
    pub signature: Option<String>,
}
crate::ser_model!(CrOrderAgreement);

/// Rails' own class names: the inverse of an association is looked up by them.
pub mod cpk {
    use loco_orm::prelude::*;

    /// `Cpk::Car`: keyed by `(make, model)`; `has_many :car_reviews, foreign_key: [:car_make,
    /// :car_model]`.
    #[model(table_name = "cpk_cars", primary_key = (make, model))]
    #[has_many(car_reviews: CarReview, foreign_key = (car_make, car_model))]
    pub struct Car {
        pub make: String,
        pub model: String,
    }
    crate::ser_model!(Car);

    /// `Cpk::CarReview`: `belongs_to :car, foreign_key: [:car_make, :car_model]`. Rails' tests switch on
    /// `automatically_invert_plural_associations`, which is off by default; here a plural inverse is named.
    #[model(table_name = "cpk_car_reviews")]
    #[belongs_to(car: Car, foreign_key = (car_make, car_model), inverse_of = car_reviews)]
    pub struct CarReview {
        pub id: Id<CarReview>,
        pub car_make: String,
        pub car_model: String,
        pub comment: Option<String>,
        pub rating: Option<i32>,
    }
    crate::ser_model!(CarReview);
}
pub use cpk::{Car as CrCar, CarReview as CrCarReview};

/// `Sharded::BlogPost`: `query_constraints :blog_id, :id`, spelled as the key; `has_many
/// :comments` over `[:blog_id, :blog_post_id]`.
#[model(table_name = "sharded_blog_posts", primary_key = (blog_id, id))]
#[has_many(comments: ShComment, foreign_key = (blog_id, blog_post_id))]
#[has_many(delete_comments: ShComment, foreign_key = (blog_id, blog_post_id), dependent = delete_all)]
#[has_many(blog_post_tags: ShBlogPostTag, foreign_key = (blog_id, blog_post_id))]
#[has_many(tags: ShTag, through = blog_post_tags, source = tag)]
pub struct ShBlogPost {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub title: Option<String>,
    pub parent_type: Option<String>,
    pub parent_id: Option<i32>,
    pub revision: Option<i32>,
}
crate::ser_model!(ShBlogPost);

/// `Sharded::Comment`: `query_constraints :blog_id, :id`; `belongs_to :blog_post` over
/// `[:blog_id, :blog_post_id]`.
#[model(table_name = "sharded_comments", primary_key = (blog_id, id))]
#[belongs_to(blog_post: ShBlogPost, foreign_key = (blog_id, blog_post_id))]
#[belongs_to(blog_post_by_id: ShBlogPost, foreign_key = blog_post_id, primary_key = id)]
pub struct ShComment {
    pub blog_id: i32,
    pub id: i64,
    pub body: Option<String>,
    pub blog_post_id: Option<i64>,
}
crate::ser_model!(ShComment);

/// `Cpk::Review`: `belongs_to :book, foreign_key: [:author_id, :number]`.
#[model(table_name = "cpk_reviews")]
#[belongs_to(book: CrBook, foreign_key = (author_id, number))]
pub struct CrReview {
    pub id: Id<CrReview>,
    pub author_id: Option<Id<CrAuthor>>,
    pub number: Option<i32>,
    pub rating: Option<i32>,
    pub comment: Option<String>,
}
crate::ser_model!(CrReview);

/// `Author#essays_2` / `#essay_categories_2` (`author.rb:195`): `has_many :essays_2, primary_key:
/// :name, class_name: "Essay", foreign_key: :author_id`, and the categories through it.
#[model(table_name = "authors")]
#[has_many(essays_2: crate::ar::assoc::t4::Essay, foreign_key = author_id, primary_key = name)]
#[has_many(essay_categories_2: crate::ar::assoc::t4::Category, through = essays_2, source = category)]
pub struct CrAuthor2 {
    pub id: Id<CrAuthor2>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(CrAuthor2);

// ---- `primary_key:` on a relation, read through a `through` (join_model_test) -------------------

use crate::ar::assoc::t4::Author as T4Author;

/// `Post` (`post.rb:174`): `has_many :categorizations_using_author_id, primary_key: :author_id,
/// foreign_key: :post_id`, `has_many :taggings_using_author_id, primary_key: :author_id, as:
/// :taggable`, and the authors / tags through them; `standard_categorizations` and the author
/// whose `author_address_extra_id` is the categorization's `author_id`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "posts")]
#[has_many(categorizations_using_author_id: crate::ar::assoc::t4::Categorization, foreign_key = post_id, primary_key = author_id)]
#[has_many(authors_using_author_id: T4Author, through = categorizations_using_author_id, source = author)]
#[has_many(taggings_using_author_id: CrTagging, as = taggable, primary_key = author_id)]
#[has_many(tags_using_author_id: CrTag, through = taggings_using_author_id, source = tag)]
#[has_many(standard_categorizations: CrCategorization, foreign_key = post_id)]
#[has_many(author_using_custom_pk: T4Author, through = standard_categorizations, source = author_using_custom_pk)]
#[has_many(authors_using_custom_pk: T4Author, through = standard_categorizations, source = authors_using_custom_pk)]
pub struct CrPost {
    pub id: Id<CrPost>,
    pub author_id: Option<i64>,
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
crate::ser_model!(CrPost);

/// `Tagging`: `belongs_to :tag`, `belongs_to :taggable, polymorphic: true` (closed over `Post`).
#[model(table_name = "taggings")]
#[belongs_to(tag: CrTag, foreign_key = tag_id)]
pub struct CrTagging {
    pub id: Id<CrTagging>,
    pub tag_id: Option<Id<CrTag>>,
    #[polymorphic(CrPost = "Post")]
    pub taggable: CrTaggingTaggable,
}
crate::ser_model!(CrTagging);

/// `Tag`.
#[model(table_name = "tags")]
pub struct CrTag {
    pub id: Id<CrTag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(CrTag);

/// `Categorization`: `belongs_to :author_using_custom_pk, class_name: "Author", foreign_key:
/// :author_id, primary_key: :author_address_extra_id` and `has_many :authors_using_custom_pk, class_name:
/// "Author", foreign_key: :id, primary_key: :category_id`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "categorizations")]
#[belongs_to(author_using_custom_pk: T4Author, foreign_key = author_id, primary_key = author_address_extra_id)]
#[has_many(authors_using_custom_pk: T4Author, foreign_key = id, primary_key = category_id)]
pub struct CrCategorization {
    pub id: Id<CrCategorization>,
    pub category_id: Option<i64>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i64>,
    pub author_id: Option<Id<T4Author>>,
    pub special: Option<bool>,
}
crate::ser_model!(CrCategorization);

/// `Sharded::BlogPostTag`: `query_constraints :blog_id, :id`; `belongs_to :blog_post`, `:tag`.
#[model(table_name = "sharded_blog_posts_tags", primary_key = (blog_id, id))]
#[belongs_to(blog_post: ShBlogPost, foreign_key = (blog_id, blog_post_id))]
#[belongs_to(tag: ShTag, foreign_key = (blog_id, tag_id))]
pub struct ShBlogPostTag {
    pub blog_id: i32,
    pub id: i64,
    pub blog_post_id: Option<i64>,
    pub tag_id: Option<i64>,
}
crate::ser_model!(ShBlogPostTag);

/// `Sharded::Tag`: `query_constraints :blog_id, :id`; `has_many :blog_post_tags`, `:blog_posts through`.
#[model(table_name = "sharded_tags", primary_key = (blog_id, id))]
#[has_many(blog_post_tags: ShBlogPostTag, foreign_key = (blog_id, tag_id))]
#[has_many(blog_posts: ShBlogPost, through = blog_post_tags, source = blog_post)]
pub struct ShTag {
    pub blog_id: i32,
    pub id: i64,
    pub name: Option<String>,
}
crate::ser_model!(ShTag);

/// `Cpk::OrderTag`: keyed by `(order_id, tag_id)`; `belongs_to :order` by the order's `id` alone and `:tag`.
#[model(table_name = "cpk_order_tags", primary_key = (order_id, tag_id))]
#[belongs_to(order: CrOrder, foreign_key = order_id, primary_key = id)]
#[belongs_to(tag: CrCpkTag, foreign_key = tag_id)]
pub struct CrOrderTag {
    pub order_id: i32,
    pub tag_id: Id<CrCpkTag>,
    pub attached_by: Option<String>,
    pub attached_reason: Option<String>,
}
crate::ser_model!(CrOrderTag);

/// `Cpk::Tag`.
#[model(table_name = "cpk_tags")]
pub struct CrCpkTag {
    pub id: Id<CrCpkTag>,
    pub name: String,
}
crate::ser_model!(CrCpkTag);

/// `Cpk::Post`: keyed by `(title, author)`.
#[model(table_name = "cpk_posts", primary_key = (title, author))]
pub struct CrCpkPost {
    pub title: String,
    pub author: String,
}
crate::ser_model!(CrCpkPost);

/// `Cpk::Comment`: `belongs_to :post, foreign_key: [:commentable_title, :commentable_author]`.
#[model(table_name = "cpk_comments")]
#[belongs_to(post: CrCpkPost, foreign_key = (commentable_title, commentable_author))]
pub struct CrCpkComment {
    pub id: Id<CrCpkComment>,
    pub commentable_title: Option<String>,
    pub commentable_author: Option<String>,
    pub commentable_type: Option<String>,
    pub text: Option<String>,
}
crate::ser_model!(CrCpkComment);

/// `Cpk::Comment` read through `belongs_to :commentable, polymorphic: true`: the target is the
/// composite-keyed `Cpk::Post`, so the reference spreads over `(commentable_title,
/// commentable_author)` next to `commentable_type` (D410 `id = (a, b)`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "cpk_comments")]
pub struct CrCpkMorphComment {
    pub id: Id<CrCpkMorphComment>,
    #[polymorphic(CrCpkPost = "Cpk::Post", id = (commentable_title, commentable_author))]
    pub commentable: Option<CrCpkCommentable>,
    pub text: Option<String>,
}
crate::ser_model!(CrCpkMorphComment);

/// `Cpk::PostgresqlIdentityTable` (PostgreSQL only): keyed by `(another_id, id)`, `id` an identity.
#[model(table_name = "cpk_postgresql_identity_table", primary_key = (another_id, id))]
pub struct CrIdentity {
    pub another_id: i32,
    #[column(default)]
    pub id: i32,
}
crate::ser_model!(CrIdentity);
