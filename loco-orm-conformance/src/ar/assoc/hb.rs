//! Unit HB models (D218): the Rails models behind `reflection_test.rb` and the habtm rows of the
//! association files, each a struct over a fixture table.
//!
//! Rulings (D218):
//! - A Rails reflection is the typed `RelationInfo::describe(Model::relation)`; `klass` is its
//!   `target` (the target model's name), `table_name` its `target_table`, `foreign_key`,
//!   `association_primary_key`, `active_record_primary_key`, `type_column` and `join_table` the
//!   link's columns.
//! - A model's name is its struct's name, so a struct here carries the Rails class name the trace
//!   records (`Firm`, `Client`, `Author`): each is its own type in this module.
#![allow(
    clippy::derive_partial_eq_without_eq,
    reason = "derived by the #[model(params)] macro expansion, which this crate cannot change"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;
use loco_orm::RelationInfo;
use serde_json::{json, Value};

/// A reflection as the oracle records it: `{__reflection, name, active_record}`; a `through`
/// reflection is opaque (`ActiveRecord::Reflection::ThroughReflection`).
#[must_use]
pub fn reflection(r: &RelationInfo) -> Value {
    if r.through {
        return json!({ "__opaque": "ActiveRecord::Reflection::ThroughReflection" });
    }
    json!({ "__reflection": r.kind, "name": r.name, "active_record": r.model })
}

/// A class (`{__class: name}`), as `assert_equal Client, reflection.klass` records it.
pub struct Class(pub &'static str);

impl crate::ser::Ser for Class {
    fn ser(&self) -> Value {
        json!({ "__class": self.0 })
    }
}

/// A list of reflections (`reflection.chain`).
pub struct Reflections(pub Vec<RelationInfo>);

impl crate::ser::Ser for Reflections {
    fn ser(&self) -> Value {
        Value::Array(self.0.iter().map(reflection).collect())
    }
}

/// One reflection.
pub struct Reflected(pub RelationInfo);

impl crate::ser::Ser for Reflected {
    fn ser(&self) -> Value {
        reflection(&self.0)
    }
}

// ---- firms, clients, accounts --------------------------------------------------------------------

/// `Firm` (`company.rb`): `has_many :clients`, `:clients_of_firm`, `:unsorted_clients_with_symbol`,
/// `has_one :account`.
#[model(table_name = "companies")]
#[has_many(clients: Client, foreign_key = client_of)]
#[has_many(clients_of_firm: Client, foreign_key = client_of)]
#[has_many(unsorted_clients_with_symbol: Client, foreign_key = client_of)]
#[has_one(account: Account, foreign_key = firm_id)]
pub struct Firm {
    pub id: Id<Firm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(Firm);

/// `Client`: a `companies` row with `client_of`.
#[model(table_name = "companies")]
pub struct Client {
    pub id: Id<Client>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<Firm>>,
}
crate::ser_model!(Client);

/// `Account`.
#[model(table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub firm_id: Option<Id<Firm>>,
    pub credit_limit: Option<i32>,
}
crate::ser_model!(Account);

// ---- `Company.belongs_to :foo` ---------------------------------------------------------------------

/// A model reached by a `belongs_to` the name of which gives the foreign key.
#[model(table_name = "companies")]
pub struct Foo {
    pub id: Id<Foo>,
}
crate::ser_model!(Foo);

/// `Xyzzy`, the `class_name:` of `bar` and `baz`.
#[model(table_name = "companies")]
pub struct Xyzzy {
    pub id: Id<Xyzzy>,
}
crate::ser_model!(Xyzzy);

/// `Company` with `belongs_to :foo`, `belongs_to :bar, class_name: "Xyzzy"`,
/// `belongs_to :baz, class_name: "Xyzzy", foreign_key: "xyzzy_id"`.
#[model(table_name = "companies")]
#[belongs_to(foo: Foo)]
#[belongs_to(bar: Xyzzy)]
#[belongs_to(baz: Xyzzy, foreign_key = xyzzy_id)]
pub struct Company {
    pub id: Id<Company>,
    pub foo_id: Option<Id<Foo>>,
    pub bar_id: Option<Id<Xyzzy>>,
    pub xyzzy_id: Option<Id<Xyzzy>>,
}
crate::ser_model!(Company);

// ---- authors, essays, subscribers -----------------------------------------------------------------

/// `Author`: `has_many :posts`, `has_one :essay, primary_key: :name`, `has_many :subscribers,
/// through: :subscriptions`, `has_many :essay_categories, through: :essays`, `has_many :comments,
/// through: :posts`, `has_many :tags, through: :posts` (nested) and `tags_with_primary_key`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_one(essay: Essay, foreign_key = writer_id, primary_key = name)]
#[has_many(essays: Essay, foreign_key = writer_id, primary_key = name)]
#[has_many(essay_categories: Category, through = essays, source = category)]
#[has_one(essay_category: Category, through = essay, source = category)]
#[has_many(books: Book, foreign_key = author_id)]
#[has_many(subscriptions: Subscription, through = books, source = subscriptions)]
#[has_many(subscribers: Subscriber, through = subscriptions, source = subscriber)]
#[has_many(comments: Comment, through = posts, source = comments)]
#[has_many(tags: Tag, through = posts, source = tags)]
#[has_many(tags_with_primary_key: PkTag, through = posts, source = tags_with_primary_key)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub organization_id: Option<String>,
}
crate::ser_model!(Author);

/// `Organization`: `has_many :authors`, `has_many :author_essay_categories, through: :authors,
/// source: :essay_categories`.
#[model(table_name = "organizations")]
#[has_many(authors: Author, foreign_key = organization_id, primary_key = name)]
#[has_many(author_essay_categories: Category, through = authors, source = essay_categories)]
pub struct Organization {
    pub id: Id<Organization>,
    pub name: Option<String>,
}
crate::ser_model!(Organization);

/// `Post`: `has_many :comments` (the foreign key is the model's own name), `taggings`, `tags`,
/// `tags_with_primary_key`, `categorizations`, and `Category`'s habtm `posts`.
#[model(table_name = "posts")]
#[belongs_to(author: Author)]
#[has_many(comments: Comment)]
#[has_many(taggings: Tagging, foreign_key = taggable_id)]
#[has_many(tags: Tag, through = taggings, source = tag)]
#[has_many(pk_taggings: PkTagging, foreign_key = taggable_id)]
#[has_many(tags_with_primary_key: PkTag, through = pk_taggings, source = tag_with_primary_key)]
#[has_many(categorizations: Categorization, foreign_key = category_id)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Option<Id<Author>>,
}
crate::ser_model!(Post);

/// `FirstPost` (`post.rb`): `belongs_to :comment_with_inverse, class_name: "Comment",
/// foreign_key: "comment_id"`.
#[model(table_name = "posts")]
#[belongs_to(comment_with_inverse: Comment, foreign_key = comment_id)]
pub struct FirstPost {
    pub id: Id<FirstPost>,
    pub comment_id: Option<Id<Comment>>,
}
crate::ser_model!(FirstPost);

/// `Comment`.
#[model(table_name = "comments")]
pub struct Comment {
    pub id: Id<Comment>,
    pub post_id: Option<Id<Post>>,
}
crate::ser_model!(Comment);

/// A `taggings` row: `belongs_to :tag`.
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub taggable_id: Option<i64>,
    pub tag_id: Option<Id<Tag>>,
}
crate::ser_model!(Tagging);

/// A `taggings` row: `belongs_to :tag_with_primary_key, class_name: "Tag", foreign_key: :tag_id,
/// primary_key: :custom_primary_key`.
#[model(table_name = "taggings")]
#[belongs_to(tag_with_primary_key: PkTag, foreign_key = tag_id, primary_key = custom_primary_key)]
pub struct PkTagging {
    pub id: Id<PkTagging>,
    pub taggable_id: Option<i64>,
    pub tag_id: Option<String>,
}
crate::ser_model!(PkTagging);

/// A `tags` row.
#[model(table_name = "tags")]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
}
crate::ser_model!(Tag);

/// A `tags` row read by its `custom_primary_key`.
#[model(table_name = "tags")]
pub struct PkTag {
    pub id: Id<PkTag>,
    pub custom_primary_key: Option<String>,
}
crate::ser_model!(PkTag);

/// `Categorization`: the `category_id` of `Post.categorizations`.
#[model(table_name = "categorizations")]
pub struct Categorization {
    pub id: Id<Categorization>,
    pub category_id: Option<i64>,
}
crate::ser_model!(Categorization);

/// `Essay`: `belongs_to :category, primary_key: :name`, `belongs_to :writer, primary_key: :name`.
#[model(table_name = "essays")]
#[belongs_to(category: Category, foreign_key = category_id, primary_key = name)]
#[belongs_to(writer: Author, foreign_key = writer_id, primary_key = name)]
pub struct Essay {
    pub id: Id<Essay>,
    pub name: Option<String>,
    pub category_id: Option<String>,
    pub writer_id: Option<String>,
}
crate::ser_model!(Essay);

/// `Category` (read by its `name`): `has_and_belongs_to_many :posts`, `has_many :post_comments,
/// through: :posts, source: :comments`, and `:products` over an overridden join table.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(posts: Post, join_table = "categories_posts")]
#[has_and_belongs_to_many(products: Product, join_table = "product_categories")]
#[has_many(post_comments: Comment, through = posts, source = comments)]
pub struct Category {
    pub id: Id<Category>,
    pub name: Option<String>,
}
crate::ser_model!(Category);

/// `Book`: `has_many :subscriptions`.
#[model(table_name = "books")]
#[has_many(subscriptions: Subscription, foreign_key = book_id)]
pub struct Book {
    pub id: Id<Book>,
    pub author_id: Option<Id<Author>>,
}
crate::ser_model!(Book);

/// `Subscription`: `belongs_to :subscriber`, `belongs_to :book`.
#[model(table_name = "subscriptions")]
#[belongs_to(subscriber: Subscriber)]
#[belongs_to(book: Book)]
pub struct Subscription {
    pub id: Id<Subscription>,
    pub subscriber_id: Option<String>,
    pub book_id: Option<Id<Book>>,
}
crate::ser_model!(Subscription);

/// `Subscriber`: keyed on the string `nick`, `has_many :subscriptions`, `has_many :books,
/// through: :subscriptions`.
#[model(table_name = "subscribers")]
#[has_many(subscriptions: Subscription, foreign_key = subscriber_id)]
#[has_many(books: Book, through = subscriptions, source = book)]
pub struct Subscriber {
    #[primary_key]
    pub nick: String,
    pub name: Option<String>,
}
crate::ser_model!(Subscriber);

// ---- pirates -------------------------------------------------------------------------------------

/// `Pirate`: `has_many :birds`, `has_and_belongs_to_many :parrots`, `has_one :ship`.
#[model(table_name = "pirates")]
#[has_many(birds: Bird, foreign_key = pirate_id)]
#[has_and_belongs_to_many(parrots: Parrot, join_table = "parrots_pirates")]
#[has_one(ship: Ship, foreign_key = pirate_id)]
pub struct Pirate {
    pub id: Id<Pirate>,
    pub catchphrase: Option<String>,
}
crate::ser_model!(Pirate);

/// `Bird`: `belongs_to :pirate`.
#[model(table_name = "birds")]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id)]
pub struct Bird {
    pub id: Id<Bird>,
    pub pirate_id: Option<Id<Pirate>>,
}
crate::ser_model!(Bird);

/// `Parrot`: `has_and_belongs_to_many :pirates`.
#[model(table_name = "parrots")]
#[has_and_belongs_to_many(pirates: Pirate, join_table = "parrots_pirates")]
pub struct Parrot {
    pub id: Id<Parrot>,
}
crate::ser_model!(Parrot);

/// `Ship`: `belongs_to :pirate`.
#[model(table_name = "ships")]
#[belongs_to(pirate: Pirate, foreign_key = pirate_id)]
pub struct Ship {
    pub id: Id<Ship>,
    pub pirate_id: Option<Id<Pirate>>,
}
crate::ser_model!(Ship);

/// A `products` row: `has_and_belongs_to_many :categories, join_table: "product_categories"`.
#[model(table_name = "products")]
#[has_and_belongs_to_many(categories: Category, join_table = "product_categories")]
pub struct Product {
    pub id: Id<Product>,
}
crate::ser_model!(Product);

// ---- nested through a habtm (`nested_through_associations_test.rb`) --------------------------------

use crate::ar::assoc::f1::Comment as F1Comment;
use crate::ar::assoc::n1;

/// `Author` with `has_many :post_categories, through: :posts, source: :categories` (a habtm
/// source) and `has_many :category_post_comments, through: :post_categories, source:
/// :post_comments` (a through over that).
#[model(table_name = "authors")]
#[has_many(posts: HabtmPost, foreign_key = author_id)]
#[has_many(post_categories: n1::Category, through = posts, source = categories)]
#[has_many(categorizations: AuthorCategorization, foreign_key = author_id)]
#[has_many(categories: n1::Category, through = categorizations, source = category)]
#[has_many(category_post_comments: F1Comment, through = categories, source = post_comments)]
pub struct HabtmAuthor {
    pub id: Id<HabtmAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(HabtmAuthor);

/// `Post` with `has_and_belongs_to_many :categories`.
#[model(table_name = "posts")]
#[has_and_belongs_to_many(categories: n1::Category, join_table = "categories_posts", foreign_key = "post_id")]
pub struct HabtmPost {
    pub id: Id<HabtmPost>,
    pub author_id: Option<Id<HabtmAuthor>>,
}
crate::ser_model!(HabtmPost);

// ---- association extensions (`extension_test.rb`, D218) -------------------------------------------
//
// A Rails association extension (`extend: Mod`, `-> { extending(Mod) }`, a block) adds methods to
// the proxy. Here it is an ordinary trait implemented for the proxy over the relation, reading the
// collection through `query()`.

use crate::ar::assoc::h1;
use loco_orm::write::{HabtmOf, HasManyOf};
use loco_orm::Relation;

/// `Developer`: `has_and_belongs_to_many :projects` (with the `find_most_recent` block) and the
/// three extended by name.
#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: h1::Project, join_table = "developers_projects", foreign_key = "developer_id")]
#[has_and_belongs_to_many(
    projects_extended_by_name: h1::Project,
    join_table = "developers_projects",
    foreign_key = "developer_id",
    association_foreign_key = "project_id"
)]
#[has_and_belongs_to_many(
    projects_extended_by_name_twice: h1::Project,
    join_table = "developers_projects",
    foreign_key = "developer_id",
    association_foreign_key = "project_id"
)]
#[has_and_belongs_to_many(
    projects_extended_by_name_and_block: h1::Project,
    join_table = "developers_projects",
    foreign_key = "developer_id",
    association_foreign_key = "project_id"
)]
pub struct ExtDeveloper {
    pub id: Id<ExtDeveloper>,
    pub name: Option<String>,
}
crate::ser_model!(ExtDeveloper);

/// `DeveloperWithExtendOption`: `has_and_belongs_to_many :projects, extend: ProjectsCategory`.
#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: h1::Project, join_table = "developers_projects", foreign_key = "developer_id")]
pub struct DeveloperWithExtendOption {
    pub id: Id<DeveloperWithExtendOption>,
    pub name: Option<String>,
}
crate::ser_model!(DeveloperWithExtendOption);

/// `Post`: `has_many :comments do def find_most_recent .. end`.
#[model(table_name = "posts", select_star)]
#[has_many(comments: F1Comment, foreign_key = post_id)]
#[has_many(comments_with_extend: F1Comment, foreign_key = post_id)]
#[has_many(comments_with_extend_2: F1Comment, foreign_key = post_id)]
pub struct ExtPost {
    pub id: Id<ExtPost>,
}
crate::ser_model!(ExtPost);

/// `ProjectsAssociationExtension`: `def find_most_recent; order("id DESC").first`.
#[allow(
    async_fn_in_trait,
    reason = "a test-only extension trait implemented and awaited inside this crate; no `Send` bound is needed"
)]
pub trait ProjectsExtension {
    async fn find_most_recent<E: loco_orm::Executor>(
        &self,
        db: &E,
    ) -> loco_orm::Result<Option<h1::Project>>;
}

impl<R: loco_orm::load::Habtm + Relation<Target = h1::Project>> ProjectsExtension
    for HabtmOf<'_, R>
{
    async fn find_most_recent<E: loco_orm::Executor>(
        &self,
        db: &E,
    ) -> loco_orm::Result<Option<h1::Project>> {
        self.query()
            .order(h1::Project::id.desc())
            .first()
            .on(db)
            .await
    }
}

/// `ProjectsAssociationExtension2`: `def find_least_recent; order("id ASC").first`.
#[allow(
    async_fn_in_trait,
    reason = "a test-only extension trait implemented and awaited inside this crate; no `Send` bound is needed"
)]
pub trait ProjectsExtension2 {
    async fn find_least_recent<E: loco_orm::Executor>(
        &self,
        db: &E,
    ) -> loco_orm::Result<Option<h1::Project>>;
}

impl<R: loco_orm::load::Habtm + Relation<Target = h1::Project>> ProjectsExtension2
    for HabtmOf<'_, R>
{
    async fn find_least_recent<E: loco_orm::Executor>(
        &self,
        db: &E,
    ) -> loco_orm::Result<Option<h1::Project>> {
        self.query()
            .order(h1::Project::id.asc())
            .first()
            .on(db)
            .await
    }
}

/// `ProjectsCategory` (`extend:` on `DeveloperWithExtendOption`): `def category; "sns"`.
pub trait ProjectsCategory {
    fn category(&self) -> &'static str;
}

impl ProjectsCategory for HabtmOf<'_, developer_with_extend_option::projects> {
    fn category(&self) -> &'static str {
        "sns"
    }
}

/// The `find_most_recent` block of `Post.comments`.
#[allow(
    async_fn_in_trait,
    reason = "a test-only extension trait implemented and awaited inside this crate; no `Send` bound is needed"
)]
pub trait CommentsExtension {
    async fn find_most_recent<E: loco_orm::Executor>(
        &self,
        db: &E,
    ) -> loco_orm::Result<Option<F1Comment>>;
}

impl<R: loco_orm::write::Owns + Relation<Target = F1Comment>> CommentsExtension
    for HasManyOf<'_, R>
{
    async fn find_most_recent<E: loco_orm::Executor>(
        &self,
        db: &E,
    ) -> loco_orm::Result<Option<F1Comment>> {
        self.query()
            .order(F1Comment::id.desc())
            .first()
            .on(db)
            .await
    }
}

/// The `find_most_recent` block and the `not_again` scope of `Post.comments`, on the relation the
/// extension is called on (`comments.offset(1).find_most_recent`, `comments.not_again`): a trait
/// for the query, so it follows the relation through `offset`/`where`/scopes.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[allow(
    async_fn_in_trait,
    reason = "a test-only extension trait implemented and awaited inside this crate; no `Send` bound is needed"
)]
pub trait CommentsQueryExtension: Sized {
    /// `scope :not_again, -> { where("comments.body NOT LIKE '%again%'") }`.
    #[must_use]
    fn not_again(self) -> Self;
    /// `def find_most_recent; order("id DESC").first`.
    async fn find_most_recent<E: loco_orm::Executor>(
        self,
        db: &E,
    ) -> loco_orm::Result<Option<F1Comment>>;
}

impl CommentsQueryExtension for loco_orm::Query<F1Comment, F1Comment, ()> {
    fn not_again(self) -> Self {
        self.filter(F1Comment::body.not_like("%again%"))
    }
    async fn find_most_recent<E: loco_orm::Executor>(
        self,
        db: &E,
    ) -> loco_orm::Result<Option<F1Comment>> {
        self.order(F1Comment::id.desc()).first().on(db).await
    }
}

/// `Project.all_as_method` / `scope :all_as_scope` (`project.rb:36-39`): class methods that answer
/// `all`, reached through an association (`developer.projects.all_as_method`). A trait for the
/// model's query, so a relation carries them like any scope.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub trait ProjectAllAs: Sized {
    /// `def self.all_as_method; all; end`.
    #[must_use]
    fn all_as_method(self) -> Self;
    /// `scope :all_as_scope, -> { all }`.
    #[must_use]
    fn all_as_scope(self) -> Self;
}

impl ProjectAllAs for loco_orm::Query<h1::Project, h1::Project, ()> {
    fn all_as_method(self) -> Self {
        self
    }
    fn all_as_scope(self) -> Self {
        self
    }
}

/// The same pair on `Comment` (`comment.rb:58-61`).
pub trait CommentAllAs: Sized {
    /// `def self.all_as_method; all; end`.
    #[must_use]
    fn all_as_method(self) -> Self;
    /// `scope :all_as_scope, -> { all }`.
    #[must_use]
    fn all_as_scope(self) -> Self;
}

impl CommentAllAs for loco_orm::Query<F1Comment, F1Comment, ()> {
    fn all_as_method(self) -> Self {
        self
    }
    fn all_as_scope(self) -> Self {
        self
    }
}

/// `SuperPirate` (`nested_attributes_test.rb:1220`): `has_many :treasures, as: :looter,
/// extend: Pirate::PostTreasuresExtension` with `accepts_nested_attributes_for :treasures`.
#[model(table_name = "pirates", params)]
#[has_many(treasures: SuperTreasure, as = looter, nested)]
pub struct SuperPirate {
    pub id: Id<SuperPirate>,
    pub catchphrase: Option<String>,
}
crate::ser_model!(SuperPirate);

/// A `Treasure` looted by a `SuperPirate`.
#[model(table_name = "treasures", params)]
pub struct SuperTreasure {
    pub id: Id<SuperTreasure>,
    pub name: Option<String>,
    #[polymorphic(SuperPirate)]
    pub looter: SuperTreasureLooter,
}
crate::ser_model!(SuperTreasure);

/// `Pirate::PostTreasuresExtension#build`: `super({ name: "from extension" }.merge(attributes))`.
///
/// The nested-attributes path builds each child through the association, so the extension is
/// applied to the attributes before they become the nested params.
pub trait PostTreasuresExtension: Sized {
    /// The params of the child `build` makes from `attributes`.
    fn build(attributes: serde_json::Value) -> Self;
}

impl PostTreasuresExtension for SuperTreasureParams {
    fn build(attributes: serde_json::Value) -> Self {
        let mut merged = serde_json::json!({ "name": "from extension" });
        if let (Some(into), Some(from)) = (merged.as_object_mut(), attributes.as_object()) {
            for (key, value) in from {
                into.insert(key.clone(), value.clone());
            }
        }
        serde_json::from_value(merged).unwrap()
    }
}

/// `Comment::OopsExtension` (`comment.rb:33-43`): `def destroy_all(*) raise OopsError end`, added by
/// `default_scope { extending OopsExtension }` and `scope :oops_comments`. A trait method cannot
/// override an inherent one, so `extending` hands back a relation of its own type, whose
/// `destroy_all` is the override; the others stay one `.0` away.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
pub struct OopsRelation<Q>(pub Q);

impl<Q> OopsRelation<Q> {
    /// `OopsExtension#destroy_all`: raises `OopsError` (a `RuntimeError`, which the oracle maps).
    ///
    /// # Errors
    /// Always.
    #[allow(
        clippy::unused_async,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    #[allow(
        clippy::unused_async_trait_impl,
        reason = "the trait method is async; the impl must keep the signature"
    )]
    pub async fn destroy_all<E: loco_orm::Executor>(self, _db: &E) -> loco_orm::Result<u64> {
        Err(loco_orm::Error::Configuration("OopsError".into()))
    }
}

/// `extending(OopsExtension)` on a relation of `Comment`.
pub trait OopsExtension: Sized {
    /// The relation, now answering `destroy_all` with the override.
    fn extending(self) -> OopsRelation<Self> {
        OopsRelation(self)
    }
}

impl OopsExtension for loco_orm::Query<F1Comment, F1Comment, ()> {}

impl<R: loco_orm::write::Owns + Relation<Target = F1Comment>> OopsExtension for HasManyOf<'_, R> {}

// ---- students and lessons (`habtm_destroy_order_test.rb`) -----------------------------------------

/// `Student`: `has_and_belongs_to_many :lessons`, `belongs_to :college` (the column only).
#[model(table_name = "students")]
#[has_and_belongs_to_many(lessons: HbLesson, join_table = "lessons_students", foreign_key = "student_id", association_foreign_key = "lesson_id")]
pub struct HbStudent {
    pub id: Id<HbStudent>,
    pub name: Option<String>,
    pub active: Option<bool>,
    pub college_id: Option<i64>,
}
crate::ser_model!(HbStudent);

/// `Lesson`: `has_and_belongs_to_many :students`.
#[model(table_name = "lessons")]
#[has_and_belongs_to_many(students: HbStudent, join_table = "lessons_students", foreign_key = "lesson_id", association_foreign_key = "student_id")]
pub struct HbLesson {
    pub id: Id<HbLesson>,
    pub name: Option<String>,
}
crate::ser_model!(HbLesson);

// ---- eager loading through a habtm (`eager_test.rb`) -----------------------------------------------

/// `Post`: `has_and_belongs_to_many :categories`.
#[model(table_name = "posts")]
#[has_and_belongs_to_many(categories: DeepCategory, join_table = "categories_posts", foreign_key = "post_id", association_foreign_key = "category_id")]
pub struct DeepPost {
    pub id: Id<DeepPost>,
}
crate::ser_model!(DeepPost);

/// `Category`: `has_many :categorizations`.
#[model(table_name = "categories")]
#[has_many(categorizations: DeepCategorization, foreign_key = category_id)]
pub struct DeepCategory {
    pub id: Id<DeepCategory>,
    pub name: Option<String>,
}
crate::ser_model!(DeepCategory);

/// `Categorization`.
#[model(table_name = "categorizations")]
pub struct DeepCategorization {
    pub id: Id<DeepCategorization>,
    pub category_id: Option<Id<DeepCategory>>,
}
crate::ser_model!(DeepCategorization);

/// `Post::NamedExtension`: `def author; "lifo"`, `def greeting; super + " :)"`.
pub trait NamedExtension {
    fn author(&self) -> &'static str {
        "lifo"
    }
    fn greeting(&self) -> String;
}

/// `has_many :comments_with_extend, extend: NamedExtension do def greeting; "hello"`: the block
/// is the base `greeting`, the module's `super + " :)"` wraps it.
impl NamedExtension for HasManyOf<'_, ext_post::comments_with_extend> {
    fn greeting(&self) -> String {
        String::from("hello :)")
    }
}

/// `has_many :comments_with_extend_2, extend: [NamedExtension, NamedExtension2]`: the later
/// module's `greeting` (`"hullo"`) is the base the first wraps.
impl NamedExtension for HasManyOf<'_, ext_post::comments_with_extend_2> {
    fn greeting(&self) -> String {
        String::from("hullo :)")
    }
}

/// `Categorization`: `belongs_to :category`, `belongs_to :author`.
#[model(table_name = "categorizations")]
#[belongs_to(category: n1::Category)]
pub struct AuthorCategorization {
    pub id: Id<AuthorCategorization>,
    pub author_id: Option<Id<HabtmAuthor>>,
    pub category_id: Option<Id<n1::Category>>,
}
crate::ser_model!(AuthorCategorization);

// ---- derived join tables (`reflection_test.rb` `test_join_table*`, D218) ---------------------------
//
// `has_and_belongs_to_many` without `join_table` takes the name Rails derives from the two tables.

/// `categories` / `products`.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(products: JtProduct)]
pub struct JtCategory {
    pub id: Id<JtCategory>,
}
crate::ser_model!(JtCategory);

#[model(table_name = "products")]
#[has_and_belongs_to_many(categories: JtCategory)]
pub struct JtProduct {
    pub id: Id<JtProduct>,
}
crate::ser_model!(JtProduct);

/// `catalog_categories` / `catalog_products` (a common prefix).
#[model(table_name = "catalog_categories")]
#[has_and_belongs_to_many(products: PrefixProduct)]
pub struct PrefixCategory {
    pub id: Id<PrefixCategory>,
}
crate::ser_model!(PrefixCategory);

#[model(table_name = "catalog_products")]
#[has_and_belongs_to_many(categories: PrefixCategory)]
pub struct PrefixProduct {
    pub id: Id<PrefixProduct>,
}
crate::ser_model!(PrefixProduct);

/// `catalog_categories` / `content_pages` (different prefixes).
#[model(table_name = "catalog_categories")]
#[has_and_belongs_to_many(pages: ContentPage)]
pub struct CatalogCategory {
    pub id: Id<CatalogCategory>,
}
crate::ser_model!(CatalogCategory);

#[model(table_name = "content_pages")]
#[has_and_belongs_to_many(categories: CatalogCategory)]
pub struct ContentPage {
    pub id: Id<ContentPage>,
}
crate::ser_model!(ContentPage);

// ---- `size` reads the counter cache (`join_model_test.rb`) -----------------------------------------

/// `Category`: `has_many :categorizations` with the counter cache `categorizations_count`.
#[model(table_name = "categories")]
#[has_many(categorizations: CountedCategorization, foreign_key = category_id, counter_cache = categorizations_count)]
pub struct CountedCategory {
    pub id: Id<CountedCategory>,
    pub name: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(CountedCategory);

#[model(table_name = "categorizations")]
pub struct CountedCategorization {
    pub id: Id<CountedCategorization>,
    pub category_id: Option<Id<CountedCategory>>,
}
crate::ser_model!(CountedCategorization);

// ---- `has_many :books, counter_cache: true` (`reflection_test.rb`) --------------------------------

/// `CounterCacheTrueAuthor`: the counter cache column defaults to `books_count`.
#[model(table_name = "authors")]
#[has_many(books: CounterBook, foreign_key = author_id, counter_cache)]
pub struct CounterTrueAuthor {
    pub id: Id<CounterTrueAuthor>,
    pub name: String,
    #[column(default)]
    pub books_count: i32,
}
crate::ser_model!(CounterTrueAuthor);

#[model(table_name = "books")]
pub struct CounterBook {
    pub id: Id<CounterBook>,
    pub author_id: Option<Id<CounterTrueAuthor>>,
}
crate::ser_model!(CounterBook);

// ---- a client whose destroy raises (`has_many_associations_test.rb`) ------------------------------

/// The `Client::raise_on_destroy` instance: the one client whose destroy raises.
pub static RAISING_RCLIENT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// `Firm`: `has_many :clients_of_firm, -> { order "id" }, class_name: "Client", foreign_key: "client_of"`.
#[model(table_name = "companies")]
#[has_many(clients_of_firm: RClient, foreign_key = client_of, scope = |q| q.filter(RClient::type_.eq("Client")).order(RClient::id.asc()))]
pub struct RFirm {
    pub id: Id<RFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(RFirm);

/// `Client` with `raise_on_destroy`: `before_destroy` raises for the marked instance.
#[model(table_name = "companies", callbacks)]
pub struct RClient {
    pub id: Id<RClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<Id<RFirm>>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<crate::int_enums::CompanyStatus>,
}
/// The Rails `Client` record carries a `metadata` attribute no column backs (`nil` here).
impl crate::ser::Ser for RClient {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["metadata"] = serde_json::Value::Null;
        v
    }
}

impl Callbacks for RClient {
    fn before_destroy(&self) -> Result<()> {
        if *self.id.get() == RAISING_RCLIENT.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(Error::aborted::<Self>(Op::Delete));
        }
        Ok(())
    }
}

/// The `with_content` block of `Post.comments` (`extension_test.rb`): `detect { |c| c.body == content }`
/// over the target, the loaded rows and the new records built into it.
#[allow(
    async_fn_in_trait,
    reason = "a test-only extension trait implemented and awaited inside this crate; no `Send` bound is needed"
)]
pub trait CommentsCollectionExtension {
    async fn with_content<E: loco_orm::Executor>(
        &mut self,
        content: &str,
        db: &E,
    ) -> loco_orm::Result<Option<loco_orm::write::TargetMember<'_, F1Comment>>>;
}

impl<R: Relation<Target = F1Comment>> CommentsCollectionExtension for loco_orm::Collection<R> {
    async fn with_content<E: loco_orm::Executor>(
        &mut self,
        content: &str,
        db: &E,
    ) -> loco_orm::Result<Option<loco_orm::write::TargetMember<'_, F1Comment>>> {
        self.load().on(db).await?;
        Ok(self.target().find(|member| match member {
            loco_orm::write::TargetMember::Stored(c) => c.body == content,
            loco_orm::write::TargetMember::Built(b) => {
                b.get(F1Comment::body).as_deref() == Some(content)
            }
        }))
    }
}

/// `the_association` of `Post.comments`: `proxy_association`, reached from the proxy or from a
/// relation narrowed from it.
pub trait CommentsAssociation<'a, R: Relation> {
    fn the_association(&self) -> HasManyOf<'a, R>;
}

impl<'a, R: Relation> CommentsAssociation<'a, R> for HasManyOf<'a, R> {
    fn the_association(&self) -> Self {
        self.proxy_association()
    }
}

impl<'a, R: Relation> CommentsAssociation<'a, R> for loco_orm::write::ScopedMany<'a, R> {
    fn the_association(&self) -> HasManyOf<'a, R> {
        self.proxy_association()
    }
}
