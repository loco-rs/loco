//! Unit KQ (D251): composite-key remainders and `query_constraints`. The `Sharded::*` and `Cpk::*`
//! models whose key has a NULL component (`Sharded::Comment`: `blog_id`; `Cpk::Order`: `shop_id`),
//! and the one whose address (`query_constraints`) is not its key (`BlogPostWithRevision`).
//!
//! A key component that is `Option<T>` is a value of the key: `blog_id IS NULL AND id = ?` is the
//! row's address in Rails, and here (`key = (blog_id, id)` with `blog_id: Option<i32>`).
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Sharded::BlogPost`: `query_constraints :blog_id, :id`, spelled as the key; `has_many :comments`
/// over `[:blog_id, :blog_post_id]` to the comments whose own `blog_id` may be NULL.
#[model(table_name = "sharded_blog_posts", primary_key = (blog_id, id))]
#[has_many(comments: KqComment, foreign_key = (blog_id, blog_post_id))]
pub struct KqBlogPost {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub title: Option<String>,
    pub parent_type: Option<String>,
    pub parent_id: Option<i32>,
    pub revision: Option<i32>,
}
crate::ser_model!(KqBlogPost);

/// `Sharded::Comment`: primary key `id`, `query_constraints :blog_id, :id` (the row's address);
/// `belongs_to :blog_post` over `[:blog_id, :blog_post_id]`. `blog_id` is nullable: a comment taken
/// off its post has none, and is still the row `blog_id IS NULL AND id = ?`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "sharded_comments", query_constraints = (blog_id, id))]
#[belongs_to(blog_post: KqBlogPost, foreign_key = (blog_id, blog_post_id))]
pub struct KqComment {
    pub id: Id<KqComment>,
    pub blog_id: Option<i32>,
    pub body: Option<String>,
    pub blog_post_id: Option<i64>,
}
crate::ser_model!(KqComment);

/// `Sharded::BlogPostWithRevision`: `query_constraints :blog_id, :revision, :id` (the row's
/// address, three columns) while its `has_many :comments, primary_key: [:blog_id, :id]` links over
/// the two columns of the key.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(
    table_name = "sharded_blog_posts",
    primary_key = (blog_id, id),
    query_constraints = (blog_id, revision, id)
)]
#[has_many(comments: KqComment, foreign_key = (blog_id, blog_post_id))]
pub struct KqBlogPostWithRevision {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub title: Option<String>,
    pub parent_type: Option<String>,
    pub parent_id: Option<i32>,
    pub revision: Option<i32>,
}
crate::ser_model!(KqBlogPostWithRevision);

/// `Cpk::Order` with a nullable `shop_id` (`Cpk::Order.create!` leaves it NULL): keyed by
/// `(shop_id, id)`, `has_one :book` / `has_many :books` over `[:shop_id, :order_id]`.
#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
#[has_many(books: KqBook, foreign_key = (shop_id, order_id))]
#[has_one(book: KqBook, foreign_key = (shop_id, order_id))]
pub struct KqOrder {
    pub shop_id: Option<i32>,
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
crate::ser_model!(KqOrder);

/// `Cpk::OrderWithNullifiedBook`: `has_one :book, foreign_key: [:shop_id, :order_id], dependent:
/// :nullify`.
#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
#[has_one(book: KqBook, foreign_key = (shop_id, order_id), dependent = nullify)]
pub struct KqNullifyingOrder {
    pub shop_id: Option<i32>,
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
crate::ser_model!(KqNullifyingOrder);

/// `Cpk::Book`: keyed by `(author_id, id)`; `belongs_to :order, foreign_key: [:shop_id,
/// :order_id]` (and `:order_explicit_fk_pk`, the same link spelled with both primary key columns).
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[belongs_to(order: KqOrder, foreign_key = (shop_id, order_id))]
#[belongs_to(order_explicit_fk_pk: KqOrder, foreign_key = (shop_id, order_id))]
pub struct KqBook {
    pub author_id: i32,
    pub id: i32,
    pub title: Option<String>,
    pub revision: Option<i32>,
    pub order_id: Option<i64>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(KqBook);

/// `Cpk::NonCpkOrder`: `self.primary_key = :id` over `cpk_orders`.
#[model(table_name = "cpk_orders")]
#[has_many(books_with_composite_primary_key: KqBookWithNonCpkOrder, foreign_key = (shop_id, order_id), primary_key = (shop_id, id), inverse_of = non_cpk_order)]
pub struct KqNonCpkOrder {
    #[column(default)]
    pub id: Id<KqNonCpkOrder>,
    pub shop_id: Option<i32>,
    pub status: Option<String>,
    #[column(default)]
    pub books_count: Option<i32>,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(KqNonCpkOrder);

/// `Cpk::BookWithNonCpkOrder`: `belongs_to :non_cpk_order, foreign_key: [:shop_id, :order_id],
/// primary_key: [:shop_id, :id], inverse_of: :books_with_composite_primary_key`.
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[belongs_to(non_cpk_order: KqNonCpkOrder, foreign_key = (shop_id, order_id), primary_key = (shop_id, id), inverse_of = books_with_composite_primary_key)]
pub struct KqBookWithNonCpkOrder {
    pub author_id: i32,
    pub id: i32,
    pub title: Option<String>,
    pub revision: Option<i32>,
    pub order_id: Option<i64>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(KqBookWithNonCpkOrder);

/// `Cpk::NonCpkBook`: `belongs_to :non_cpk_order, foreign_key: [:order_id]` (one column of the
/// order's own `id`), over the composite-key table `cpk_books`.
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[belongs_to(non_cpk_order: KqNonCpkOrder, foreign_key = order_id)]
pub struct KqNonCpkBook {
    pub author_id: i32,
    pub id: i32,
    pub title: Option<String>,
    pub revision: Option<i32>,
    pub order_id: Option<Id<KqNonCpkOrder>>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(KqNonCpkBook);

/// `Cpk::BookWithOrderAgreements`: `belongs_to :order` over `[:shop_id, :order_id]`, and the order's
/// agreements through it (`has_many :order_agreements, through: :order`). Its `has_one :order_agreement,
/// through: :order, source: :order_agreements` reads the first row of a `has_many` source.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[belongs_to(order: crate::ar::cr::CrOrder, foreign_key = (shop_id, order_id))]
#[has_many(order_agreements: crate::ar::cr::CrOrderAgreement, through = order, source = order_agreements)]
#[has_one(order_agreement: crate::ar::cr::CrOrderAgreement, through = order, source = order_agreements)]
pub struct KqBookWithOrderAgreements {
    pub author_id: i32,
    pub id: i32,
    pub title: Option<String>,
    pub revision: Option<i32>,
    pub order_id: Option<i64>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(KqBookWithOrderAgreements);

/// `Cpk::Author` as `Cpk::Book`'s owner here: `has_many :books` over the author's `id`.
#[model(table_name = "cpk_authors")]
#[has_many(books: KqAuthoredBook, foreign_key = author_id)]
pub struct KqAuthor {
    pub id: Id<KqAuthor>,
    pub name: Option<String>,
}
crate::ser_model!(KqAuthor);

/// `Cpk::Book` built through `author.books.build(id: [nil, 1])` and handed to a `Cpk::Order` with no
/// shop (`shop_id` NULL): `belongs_to :author` and `belongs_to :order` over `[:shop_id, :order_id]`.
#[model(table_name = "cpk_books", primary_key = (author_id, id))]
#[belongs_to(author: KqAuthor)]
#[belongs_to(order: KqOrder, foreign_key = (shop_id, order_id))]
pub struct KqAuthoredBook {
    pub author_id: Id<KqAuthor>,
    pub id: i32,
    pub title: Option<String>,
    pub revision: Option<i32>,
    pub order_id: Option<i64>,
    pub shop_id: Option<i32>,
}
crate::ser_model!(KqAuthoredBook);

/// `Sharded::Blog`: `sharded_blogs.id` is a bigint (`DyBlog` reads it as `i32`, which Postgres refuses).
#[model(table_name = "sharded_blogs")]
pub struct KqBlog {
    pub id: i64,
    pub name: Option<String>,
}
crate::ser_model!(KqBlog);
