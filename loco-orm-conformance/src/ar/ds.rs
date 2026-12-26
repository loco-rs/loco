//! Unit DS (D217): models of the default-scope, `create_with`, `rewhere`, `unscope` and
//! `extending` rows.
//!
//! `alias_attribute :comments_count, :legacy_comments_count` is a second associated const of
//! the column (D162); `extending` is a trait implemented for `Query<M>`.
#![allow(missing_docs, non_upper_case_globals)]

use loco_orm::prelude::*;

/// `Post` (`post.rb`) with `alias_attribute :text, :body` and
/// `alias_attribute :comments_count, :legacy_comments_count`, over the whole `posts` row.
#[model(table_name = "posts")]
pub struct DsPost {
    pub id: Id<DsPost>,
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
crate::ser_model!(DsPost);

impl DsPost {
    /// `alias_attribute :text, :body`.
    pub const text: ds_post::body = ds_post::body;
    /// `alias_attribute :comments_count, :legacy_comments_count`.
    pub const comments_count: ds_post::legacy_comments_count = ds_post::legacy_comments_count;
}

/// An `essays` row (`essay.rb`): `belongs_to :writer, polymorphic: true`. The polymorphic
/// reference is its two columns, `writer_type` and `writer_id`.
#[model(table_name = "essays")]
pub struct DsEssay {
    pub id: Id<DsEssay>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    pub writer_id: Option<String>,
    pub writer_type: Option<String>,
    pub category_id: Option<String>,
    pub author_id: Option<String>,
    pub book_id: Option<i64>,
}
crate::ser_model!(DsEssay);

/// A shape for the names a select list gives its entries: `title AS post_title`.
#[model(table_name = "posts")]
pub struct TitleAs {
    pub id: Id<TitleAs>,
    pub post_title: String,
}
crate::ser_model!(TitleAs);

// ---- default scope on association loads ---------------------------------------------------------

/// `BadReference` (`reference.rb`): `default_scope { where(favorite: false) }` over `references`.
#[model(table_name = "references", default_scope = not_favorite)]
pub struct BadReference {
    pub id: Id<BadReference>,
    pub person_id: Option<Id<DsPerson>>,
    pub job_id: Option<i32>,
    pub favorite: Option<bool>,
    #[column(default)]
    pub lock_version: Option<i32>,
}
crate::ser_model!(BadReference);

fn not_favorite(q: Query<BadReference>) -> Query<BadReference> {
    q.filter(BadReference::favorite.eq(false))
}

/// `Person` (`person.rb`) reduced to its `BadReference` associations:
/// `has_many :bad_references` and
/// `has_many :fixed_bad_references, -> { where favorite: true }, class_name: "BadReference"`.
#[model(table_name = "people")]
#[has_many(bad_references: BadReference, foreign_key = person_id)]
#[has_many(fixed_bad_references: BadReference, foreign_key = person_id,
    scope = |q| q.rewhere(BadReference::favorite.eq(true)))]
pub struct DsPerson {
    pub id: Id<DsPerson>,
    pub first_name: String,
}
crate::ser_model!(DsPerson);

/// `FirstPost` (`post.rb`): `default_scope { where(id: 1) }` over `posts`, with
/// `has_many :comments, foreign_key: :post_id`.
#[model(table_name = "posts", default_scope = first_only)]
#[has_many(comments: FirstComment, foreign_key = post_id)]
pub struct FirstPost {
    pub id: Id<FirstPost>,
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
crate::ser_model!(FirstPost);

fn first_only(q: Query<FirstPost>) -> Query<FirstPost> {
    q.filter(FirstPost::id.eq(Id::new(1)))
}

/// `Comment` with `belongs_to :first_post, foreign_key: :post_id` (`comment.rb:23`).
#[model(table_name = "comments")]
#[belongs_to(first_post: FirstPost, foreign_key = post_id)]
pub struct FirstComment {
    pub id: Id<FirstComment>,
    pub post_id: Id<FirstPost>,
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
crate::ser_model!(FirstComment);

/// `SpecialPostWithDefaultScope` with the `author_id` column an association reads:
/// `default_scope { where(id: [1, 5, 6]) }`.
#[model(table_name = "posts", default_scope = ids_one_five_six)]
pub struct SpecialPostDs {
    pub id: Id<SpecialPostDs>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(SpecialPostDs);

fn ids_one_five_six(q: Query<SpecialPostDs>) -> Query<SpecialPostDs> {
    q.filter(SpecialPostDs::id.in_list([Id::new(1), Id::new(5), Id::new(6)]))
}

/// `Author` (`author.rb`) reduced to the associations whose targets carry a default scope:
/// `has_one :first_post`, `has_many :first_posts`, `has_many :special_posts_with_default_scope`
/// and `has_many :posts`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "authors")]
#[has_one(first_post: FirstPost, foreign_key = author_id)]
#[has_many(special_posts_with_default_scope: SpecialPostDs, foreign_key = author_id)]
#[has_many(posts: DsPost, foreign_key = author_id)]
#[has_many(comment_on_first_post: FirstComment, through = first_post, source = comments,
    scope = |q| q.order(FirstComment::id.asc()))]
pub struct DsAuthor {
    pub id: Id<DsAuthor>,
    pub name: String,
}
crate::ser_model!(DsAuthor);

// ---- `create_with` through a belongs_to ----------------------------------------------------------

/// `Client` (`company.rb`): `belongs_to :bob_firm, -> { where name: "Bob" }, class_name: "Firm",
/// foreign_key: "client_of"`.
#[model(table_name = "companies")]
#[belongs_to(bob_firm: crate::ar::assoc::Company, foreign_key = client_of,
    scope = |q| q.filter(crate::ar::assoc::Company::name.eq("Bob")))]
pub struct DsClient {
    pub id: Id<DsClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<crate::ar::assoc::Company>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}
crate::ser_model!(DsClient);

// ---- default scope that is not a filter on `approved` ---------------------------------------------

/// `Topic` with `default_scope { where(approved: true) }` (`dup_test.rb:170`).
#[model(table_name = "topics", default_scope = approved_only)]
pub struct DsTopic {
    pub id: Id<DsTopic>,
    pub title: Option<String>,
    pub approved: Option<bool>,
}
crate::ser_model!(DsTopic);

fn approved_only(q: Query<DsTopic>) -> Query<DsTopic> {
    q.filter(DsTopic::approved.eq(true))
}

/// `Topic.anonymous_extension` (`topic.rb:25`): `scope :anonymous_extension, -> { } do def one; 1;
/// end end`: a module added to one relation is a trait on the query of the model.
pub trait AnonymousExtension {
    /// The extension's `one`.
    fn anonymous_one(&self) -> i32;
}

impl<S, L> AnonymousExtension for Query<DsTopic, S, L> {
    fn anonymous_one(&self) -> i32 {
        1
    }
}

/// `Post` with `has_many :lazy_readers` (a `LazyReader` default scope, `skimmer = true`) and
/// `has_many :lazy_readers_skimmers_or_not, -> { where(skimmer: [true, false]) }`.
#[model(table_name = "posts")]
#[has_many(lazy_readers: crate::ar::assoc::t4::LazyReader, foreign_key = post_id)]
#[has_many(lazy_readers_skimmers_or_not: crate::ar::assoc::t4::LazyReader, foreign_key = post_id,
    scope = |q| q.rewhere(crate::ar::assoc::t4::LazyReader::skimmer.in_list([true, false])))]
pub struct DsLazyPost {
    pub id: Id<DsLazyPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(DsLazyPost);

/// `ProjectUnscopingDavidDefaultScope` (`project.rb`): `has_and_belongs_to_many :developers,
/// -> { unscope(where: :name) }, class_name: "LazyBlockDeveloperCalledDavid"`: the target's
/// default scope (`where(name: "David")`) is taken off the link.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "projects")]
#[has_and_belongs_to_many(developers: crate::ar::assoc::d1::CalledDavid, join_table = "developers_projects",
    foreign_key = "project_id", association_foreign_key = "developer_id",
    scope = |q| q.unscope(crate::ar::assoc::d1::CalledDavid::name))]
pub struct DsProject {
    pub id: Id<DsProject>,
    pub name: Option<String>,
}
crate::ser_model!(DsProject);

/// `Post::NamedExtension` / `Author::NamedExtension` (`post.rb:16`, `author.rb`): a module added to
/// one relation with `extending(..)`. Here it is a trait implemented for the query of any model
/// and brought into scope where the extension is wanted; `extended()` is the relation carrying
/// it, and `author()` the method the module defines.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub trait NamedExtension: Sized {
    /// `relation.extending(NamedExtension)`: the relation, now answering the module's methods.
    #[must_use]
    fn extended(self) -> Self;
    /// `NamedExtension#author`.
    fn author(&self) -> &'static str;
}

impl<M: loco_orm::Model, S, L> NamedExtension for Query<M, S, L> {
    fn extended(self) -> Self {
        self
    }
    fn author(&self) -> &'static str {
        "lifo"
    }
}
