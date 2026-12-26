//! Unit CK (D187): composite primary keys. `Cpk::Order` (`cpk/order.rb`) declares
//! `self.primary_key = [:shop_id, :id]` over a table whose schema has `id` as the only key;
//! the generated `CpkOrder` keeps the schema's view, this is the model's.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Cpk::Order`: keyed by `(shop_id, id)`, the struct listing the key fields in that order.
#[model(table_name = "cpk_orders", primary_key = (shop_id, id))]
pub struct CkOrder {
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
crate::ser_model!(CkOrder);

/// `Sharded::Comment` as the table keys it: `query_constraints :blog_id, :id` over a primary
/// key `id` (D243). `blog_id` is a constraint column a `nullify` sets NULL, so the row read back
/// is keyed by `id` alone; `CkOrder`-style `key = (blog_id, id)` is the model for the non-NULL case
/// (`ShComment`).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "sharded_comments")]
#[belongs_to(blog_post: CkBlogPost, foreign_key = (blog_id, blog_post_id))]
pub struct CkComment {
    pub id: Id<CkComment>,
    pub body: Option<String>,
    pub blog_post_id: Option<i64>,
    pub blog_id: Option<i32>,
}
crate::ser_model!(CkComment);

/// `Sharded::BlogPost`: `has_many :comments` over `[:blog_id, :blog_post_id]`, the comments
/// keyed by `id` (see [`CkComment`]).
#[model(table_name = "sharded_blog_posts", primary_key = (blog_id, id))]
#[has_many(comments: CkComment, foreign_key = (blog_id, blog_post_id))]
#[has_many(blog_post_tags: CkBlogPostTag, foreign_key = (blog_id, blog_post_id))]
#[has_many(tags: CkTag, through = blog_post_tags, source = tag)]
pub struct CkBlogPost {
    pub blog_id: i32,
    #[column(default)]
    pub id: i64,
    pub title: Option<String>,
    pub parent_type: Option<String>,
    pub parent_id: Option<i32>,
    pub revision: Option<i32>,
}
crate::ser_model!(CkBlogPost);

/// `Sharded::BlogPostTag` with a database-generated `id`: `query_constraints :blog_id, :id`.
#[model(table_name = "sharded_blog_posts_tags", primary_key = (blog_id, id))]
#[belongs_to(blog_post: CkBlogPost, foreign_key = (blog_id, blog_post_id))]
#[belongs_to(tag: CkTag, foreign_key = (blog_id, tag_id))]
pub struct CkBlogPostTag {
    #[column(default)]
    pub id: i64,
    pub blog_id: i32,
    pub blog_post_id: Option<i64>,
    pub tag_id: Option<i64>,
}
crate::ser_model!(CkBlogPostTag);

/// `Sharded::Tag` with a database-generated `id`.
#[model(table_name = "sharded_tags", primary_key = (blog_id, id))]
#[has_many(blog_post_tags: CkBlogPostTag, foreign_key = (blog_id, tag_id))]
#[has_many(blog_posts: CkBlogPost, through = blog_post_tags, source = blog_post)]
pub struct CkTag {
    #[column(default)]
    pub id: i64,
    pub name: Option<String>,
    pub blog_id: i32,
}
crate::ser_model!(CkTag);

/// `Cart` (`test/models/cart.rb`): `self.primary_key = [:shop_id, :id]` over a struct that lists
/// `id` first. The key order is the declaration, not the field order (D243).
#[model(table_name = "carts", primary_key = (shop_id, id))]
pub struct CkCart {
    pub id: i64,
    pub shop_id: i64,
    pub title: Option<String>,
}
crate::ser_model!(CkCart);

/// `Cpk::Tag`: `has_many :order_tags`, `has_many :orders, through: :order_tags`.
#[model(table_name = "cpk_tags")]
#[has_many(order_tags: CkOrderTag, foreign_key = tag_id)]
#[has_many(orders: crate::ar::cr::CrOrder, through = order_tags, source = order)]
pub struct CkCpkTag {
    pub id: Id<CkCpkTag>,
    pub name: String,
}
crate::ser_model!(CkCpkTag);

/// `Cpk::OrderTag`: keyed by `(order_id, tag_id)`; `belongs_to :order` by the order's `id` alone.
#[model(table_name = "cpk_order_tags", primary_key = (order_id, tag_id))]
#[belongs_to(order: crate::ar::cr::CrOrder, foreign_key = order_id, primary_key = id)]
#[belongs_to(tag: CkCpkTag, foreign_key = tag_id)]
pub struct CkOrderTag {
    pub order_id: i32,
    pub tag_id: Id<CkCpkTag>,
    pub attached_by: Option<String>,
    pub attached_reason: Option<String>,
}
crate::ser_model!(CkOrderTag);
