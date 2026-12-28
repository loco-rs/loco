//! Unit T3: single-table inheritance families the deferred `sti` rows need (D126).
//!
//! `topics` (`Topic`, `Reply`, `SillyReply`), `companies` with associations over its subtypes,
//! `posts` (`Post`, `SpecialPost`, `StiPost`) and the `people`/`memberships` hierarchy. Each
//! family follows T2 (D116): a `#[db_enum]` of class names, a base model with an optional
//! discriminator, one model per subtype and a closed `#[sti_enum]`.
#![allow(missing_docs)]

use crate::ser::Ser;
use loco_orm::prelude::*;
use loco_orm::Model;
use serde_json::{json, Value};

// ---- topics ----------------------------------------------------------------------------------

#[db_enum]
pub enum WhichTopic {
    #[stored("Reply")]
    Reply,
    #[stored("BlankTopic")]
    BlankTopic,
}

macro_rules! topic {
    ($(#[$m:meta])* $name:ident, $($kind:tt)+) => {
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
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
            pub parent_id: Option<Id<Topic>>,
            pub parent_title: Option<String>,
            #[column(name = "type")]
            pub type_: $($kind)+,
            #[column(name = "group")]
            pub group_: Option<String>,
            #[timestamp(none)]
            pub created_at: Option<NaiveDateTime>,
            #[timestamp(none)]
            pub updated_at: Option<NaiveDateTime>,
        }
        /// `serialize :content`: Rails reads the YAML scalar (`--- text\n...\n`) as the text.
        impl Ser for $name {
            fn ser(&self) -> Value {
                let mut v = as_class(self);
                if let Some(Value::String(text)) = v["attributes"].get_mut("content") {
                    *text = yaml_scalar(text);
                }
                v
            }
        }
    };
}

/// A YAML document holding one plain scalar, as `serialize :content` writes it; any other text
/// is returned as it is.
pub(crate) fn yaml_scalar(text: &str) -> String {
    text.strip_prefix("--- ")
        .map_or(text, |rest| {
            rest.strip_suffix("\n...\n")
                .or_else(|| rest.strip_suffix('\n'))
                .unwrap_or(rest)
        })
        .to_owned()
}

pub(crate) use topic as topic_row;

topic! {
    /// `Topic`: the base class; `has_many :replies, foreign_key: "parent_id"`.
    #[model(table_name = "topics", sti(column = type_))]
    #[has_many(replies: Reply, foreign_key = parent_id)]
    #[has_many(open_replies: Reply, foreign_key = parent_id, scope = |q| q.filter(Reply::approved.eq(true)))]
    Topic, Option<WhichTopic>
}

topic! {
    /// `Reply < Topic`: `belongs_to :topic, foreign_key: "parent_id", counter_cache: true`.
    #[model(table_name = "topics", sti(column = type_, kinds = [WhichTopic::Reply], within = [Topic]))]
    #[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
    #[belongs_to(regexp_topic: Topic, foreign_key = parent_id, scope = |q| q.filter(Topic::title.regexp("rails")))]
    Reply, WhichTopic
}

#[scopes]
impl Topic {
    /// `scope :rejected, -> { where(approved: false) }`.
    #[scope]
    pub fn rejected(q: Query<Topic>) -> Query<Topic> {
        q.filter(Topic::approved.eq(false))
    }

    /// `def self.nested_scoping(scope); scope.base; end`, with `scope :base, -> { all }`: the relation given.
    #[scope]
    pub fn nested_scoping(_q: Query<Topic>, scope: Query<Reply>) -> Query<Reply> {
        scope
    }
}

#[scopes]
impl Reply {
    /// `scope :approved, -> { where(approved: true) }`.
    #[scope]
    pub fn approved_only(q: Query<Reply>) -> Query<Reply> {
        q.filter(Reply::approved.eq(true))
    }

    /// `scope :ordered, -> { Reply.order(:id) }`: a relation of its own, whatever it is called on.
    #[scope]
    pub fn ordered(_q: Query<Reply>) -> Query<Reply> {
        Reply::query().order(Reply::id.asc())
    }
}

topic! {
    /// `BlankTopic < Topic` (`def blank? = true`; `finder_test`, D820).
    #[model(table_name = "topics", sti(column = type_, kinds = [WhichTopic::BlankTopic], within = [Topic]))]
    BlankTopic, WhichTopic
}

#[sti_enum(base = Topic, kind = WhichTopic, column = type_)]
pub enum AnyTopic {
    #[base]
    Topic(Topic),
    Reply(Reply),
    BlankTopic(BlankTopic),
}

impl Ser for AnyTopic {
    #[allow(
        clippy::option_if_let_else,
        reason = "the explicit match mirrors the Rails branch being ported"
    )]
    fn ser(&self) -> Value {
        json!({ "__class": match self.kind() {
            None => "Topic",
            Some(kind) => loco_orm::__private::DbEnum::as_db(&kind),
        } })
    }
}

/// A record of a hierarchy, named by its stored class (`SpecialPost`), as Rails' `assert_equal`
/// records it.
pub fn as_class<M: Model>(m: &M) -> Value {
    let mut v = crate::ser::record(m);
    if let Some(class) = v["attributes"]["type"].as_str().map(str::to_owned) {
        v["__record"] = Value::String(class);
    }
    v
}

// ---- authors, posts, comments -----------------------------------------------------------------

/// The class names stored in `posts.type` (`Post` itself is stored by the fixtures).
#[db_enum]
pub enum WhichPost {
    #[stored("Post")]
    Post,
    #[stored("SpecialPost")]
    SpecialPost,
    #[stored("StiPost")]
    StiPost,
    #[stored("SubStiPost")]
    SubStiPost,
    #[stored("SubAbstractStiPost")]
    SubAbstractStiPost,
    #[stored("ConditionalStiPost")]
    ConditionalStiPost,
    #[stored("SubConditionalStiPost")]
    SubConditionalStiPost,
}

/// The class names stored in `comments.type` (`Comment` itself is stored by the fixtures).
#[db_enum]
pub enum WhichComment {
    #[stored("Comment")]
    Comment,
    #[stored("SpecialComment")]
    SpecialComment,
    #[stored("SubSpecialComment")]
    SubSpecialComment,
    #[stored("VerySpecialComment")]
    VerySpecialComment,
}

/// `Author`: `has_many :posts`, `:special_posts`, and the comments through them.
#[model(table_name = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(special_posts: SpecialPost, foreign_key = author_id)]
#[has_many(very_special_comments: VerySpecialComment, through = posts, source = very_special_comment)]
#[has_many(special_post_comments: Comment, through = special_posts, source = comments)]
#[has_many(special_nonexistent_posts: SpecialPost, foreign_key = author_id,
    scope = |q| q.filter(SpecialPost::body.eq("nonexistent")))]
#[has_many(special_nonexistent_post_comments: Comment, through = special_nonexistent_posts, source = comments,
    scope = |q| q.filter(Comment::post_id.eq(Id::<Post>::new(0))))]
#[has_many(sti_posts: StiPost, foreign_key = author_id)]
#[has_many(sti_post_comments: Comment, through = sti_posts, source = comments)]
#[has_many(categorizations: Categorization, foreign_key = author_id)]
#[has_many(categories: Category, through = categorizations, source = category)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(Author);

macro_rules! post {
    ($(#[$m:meta])* $name:ident, $($kind:tt)+) => {
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
            pub author_id: Option<Id<Author>>,
            pub title: String,
            pub body: String,
            #[column(name = "type")]
            pub type_: $($kind)+,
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
        impl Ser for $name {
            fn ser(&self) -> Value {
                as_class(self)
            }
        }
    };
}

post! {
    /// `Post`: `belongs_to :author`, `has_many :comments`, `:special_comments`, `has_one
    /// :very_special_comment`.
    #[model(table_name = "posts", sti(column = type_))]
    #[belongs_to(author: Author)]
    #[has_many(comments: Comment, foreign_key = post_id)]
    #[has_many(special_comments: SpecialComment, foreign_key = post_id)]
    #[has_one(very_special_comment: VerySpecialComment, foreign_key = post_id)]
    #[has_one(
        very_special_comment_with_post: VerySpecialComment,
        foreign_key = post_id,
        scope = |q| q.includes(VerySpecialComment::post)
    )]
    #[has_many(taggings: Tagging, as = taggable)]
    #[has_many(tags: Tag, through = taggings, source = tag)]
    #[has_many(funky_tags: Tag, through = taggings, source = tag)]
    #[has_many(super_tags: Tag, through = taggings, source = super_tag)]
    #[has_and_belongs_to_many(
        special_categories: SpecialCategory,
        join_table = "categories_posts",
        association_foreign_key = "category_id"
    )]
    Post, Option<WhichPost>
}

post! {
    /// `SpecialPost < Post`.
    #[model(table_name = "posts", sti(column = type_, kinds = [WhichPost::SpecialPost], within = [Post]))]
    #[belongs_to(author: Author)]
    #[has_many(comments: Comment, foreign_key = post_id)]
    #[has_many(taggings: Tagging, as = taggable)]
    #[has_many(opt_taggings: crate::ar::assoc::ah::AhOptTagging, as = taggable)]
    #[has_one(opt_tagging: crate::ar::assoc::ah::AhOptTagging, as = taggable)]
    SpecialPost, WhichPost
}

post! {
    /// `StiPost < Post`: `has_one :special_comment`.
    #[model(table_name = "posts", sti(column = type_, kinds = [WhichPost::StiPost, WhichPost::SubStiPost], within = [Post]))]
    #[belongs_to(author: Author)]
    #[has_one(special_comment: SpecialComment, foreign_key = post_id)]
    #[has_many(comments: Comment, foreign_key = post_id)]
    StiPost, WhichPost
}

post! {
    /// `SubStiPost < StiPost`.
    #[model(table_name = "posts", sti(column = type_, kinds = [WhichPost::SubStiPost], within = [Post, StiPost]))]
    #[belongs_to(author: Author)]
    #[has_many(comments: Comment, foreign_key = post_id)]
    #[has_many(taggings: Tagging, as = taggable)]
    SubStiPost, WhichPost
}

post! {
    /// `SubAbstractStiPost < AbstractStiPost < Post`: `AbstractStiPost` is `abstract_class` with
    /// `self.base_class` of its own, so a polymorphic reference stores `SubAbstractStiPost`.
    #[model(table_name = "posts", sti(column = type_, kinds = [WhichPost::SubAbstractStiPost], within = [Post], base = Self))]
    #[has_many(taggings: Tagging, as = taggable)]
    SubAbstractStiPost, WhichPost
}

post! {
    /// `ConditionalStiPost < Post`: `default_scope { where(title: "Untitled") }`.
    #[model(
        table_name = "posts",
        default_scope = untitled,
        sti(column = type_, kinds = [WhichPost::ConditionalStiPost, WhichPost::SubConditionalStiPost], within = [Post])
    )]
    ConditionalStiPost, WhichPost
}

fn untitled(q: Query<ConditionalStiPost>) -> Query<ConditionalStiPost> {
    q.filter(ConditionalStiPost::title.eq("Untitled"))
}

post! {
    /// `SubConditionalStiPost < ConditionalStiPost`: the same default scope.
    #[model(
        table_name = "posts",
        default_scope = sub_untitled,
        sti(column = type_, kinds = [WhichPost::SubConditionalStiPost], within = [Post, ConditionalStiPost])
    )]
    SubConditionalStiPost, WhichPost
}

fn sub_untitled(q: Query<SubConditionalStiPost>) -> Query<SubConditionalStiPost> {
    q.filter(SubConditionalStiPost::title.eq("Untitled"))
}

impl Post {
    /// `scope :containing_the_letter_a, -> { where("body LIKE '%a%'") }`.
    #[must_use]
    pub fn containing_the_letter_a() -> Query<Self> {
        Self::query().filter(Self::body.contains("a"))
    }
}

impl SpecialPost {
    /// `scope :containing_the_letter_a`, inherited.
    #[must_use]
    pub fn containing_the_letter_a() -> Query<Self> {
        Self::query().filter(Self::body.contains("a"))
    }
}

macro_rules! comment {
    ($(#[$m:meta])* $name:ident, $($kind:tt)+) => {
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
            pub post_id: Id<Post>,
            pub body: String,
            #[column(name = "type")]
            pub type_: $($kind)+,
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
        /// `enum :label, [:default, :child]`: Rails reads the name.
        impl Ser for $name {
            fn ser(&self) -> Value {
                let mut v = as_class(self);
                let label = match v["attributes"]["label"].as_i64() {
                    Some(0) => json!("default"),
                    Some(1) => json!("child"),
                    // `ser::record` already prints an integer enum by name.
                    _ => v["attributes"]["label"].clone(),
                };
                v["attributes"]["label"] = label;
                v
            }
        }
    };
}

comment! {
    /// `Comment`: `belongs_to :post`.
    #[model(table_name = "comments", sti(column = type_))]
    #[belongs_to(post: Post)]
    Comment, Option<WhichComment>
}

comment! {
    /// `SpecialComment < Comment` (`SubSpecialComment < SpecialComment` is a descendant).
    #[model(
        table_name = "comments",
        default_scope = not_deleted,
        sti(column = type_, kinds = [WhichComment::SpecialComment, WhichComment::SubSpecialComment], within = [Comment])
    )]
    #[belongs_to(post: Post)]
    SpecialComment, WhichComment
}

/// `default_scope { where(deleted_at: nil) }`.
fn not_deleted(q: Query<SpecialComment>) -> Query<SpecialComment> {
    q.filter(SpecialComment::deleted_at.is_null())
}

comment! {
    /// `VerySpecialComment < Comment`.
    #[model(table_name = "comments", sti(column = type_, kinds = [WhichComment::VerySpecialComment], within = [Comment]))]
    #[belongs_to(post: Post)]
    VerySpecialComment, WhichComment
}

comment! {
    /// `SpecialComment` with `has_one :author, through: :post` (`comment.rb`).
    #[model(
        table_name = "comments",
        sti(column = type_, kinds = [WhichComment::SpecialComment, WhichComment::SubSpecialComment])
    )]
    #[belongs_to(post: Post)]
    #[has_one(author: Author, through = post, source = author)]
    AuthoredSpecialComment, WhichComment
}

// ---- categories --------------------------------------------------------------------------------

#[db_enum]
pub enum WhichCategory {
    #[stored("Category")]
    Category,
    #[stored("SpecialCategory")]
    SpecialCategory,
}

macro_rules! category {
    ($(#[$m:meta])* $name:ident, $($kind:tt)+) => {
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
            pub name: String,
            #[column(name = "type")]
            pub type_: $($kind)+,
            pub categorizations_count: Option<i32>,
        }
        impl Ser for $name {
            fn ser(&self) -> Value {
                as_class(self)
            }
        }
    };
}

category! {
    /// `Category`: `has_many :authors, through: :categorizations`.
    #[model(table_name = "categories", sti(column = type_))]
    #[has_many(categorizations: Categorization, foreign_key = category_id)]
    #[has_many(authors: Author, through = categorizations, source = author)]
    Category, Option<WhichCategory>
}

category! {
    /// `SpecialCategory < Category`.
    #[model(table_name = "categories", sti(column = type_, kinds = [WhichCategory::SpecialCategory], within = [Category]))]
    SpecialCategory, WhichCategory
}

// ---- developers, projects ----------------------------------------------------------------------

#[db_enum]
pub enum WhichProject {
    #[stored("SpecialProject")]
    SpecialProject,
}

/// `Developer`: `has_and_belongs_to_many :projects` and `:special_projects`;
/// `has_many :firms, through: :contracts, source: :firm`.
#[model(table_name = "developers")]
#[has_many(contracts: Contract, foreign_key = developer_id)]
#[has_many(firms: crate::ar::assoc::t2::Firm, through = contracts, source = firm)]
#[has_and_belongs_to_many(projects: Project, join_table = "developers_projects")]
#[has_and_belongs_to_many(
    special_projects: SpecialProject,
    join_table = "developers_projects",
    association_foreign_key = "project_id"
)]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
impl Ser for Developer {
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["attributes"]["last_name"] = Value::Null;
        v
    }
}

macro_rules! project {
    ($(#[$m:meta])* $name:ident, $($kind:tt)+) => {
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
            pub name: Option<String>,
            #[column(name = "type")]
            pub type_: $($kind)+,
            pub firm_id: Option<i64>,
            pub mentor_id: Option<i32>,
        }
        impl Ser for $name {
            fn ser(&self) -> Value {
                as_class(self)
            }
        }
    };
}

project! {
    /// `Project`.
    #[model(table_name = "projects", sti(column = type_))]
    #[has_and_belongs_to_many(developers: Developer, join_table = "developers_projects")]
    Project, Option<WhichProject>
}

project! {
    /// `SpecialProject < Project`.
    #[model(table_name = "projects", sti(column = type_, kinds = [WhichProject::SpecialProject], within = [Project]))]
    #[has_and_belongs_to_many(developers: Developer, join_table = "developers_projects")]
    SpecialProject, WhichProject
}

/// `Categorization`: `belongs_to :category`, `:author`.
#[model(table_name = "categorizations")]
#[belongs_to(category: Category)]
#[belongs_to(author: Author)]
pub struct Categorization {
    pub id: Id<Categorization>,
    pub category_id: Option<Id<Category>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i32>,
    pub author_id: Option<Id<Author>>,
    pub special: Option<bool>,
}
crate::ser_model!(Categorization);

// ---- tags and taggings -------------------------------------------------------------------------

/// `Tag`: `has_many :taggings`, `has_one :tagging`.
#[model(table_name = "tags")]
#[has_many(taggings: Tagging, foreign_key = tag_id)]
#[has_one(tagging: Tagging, foreign_key = tag_id)]
pub struct Tag {
    pub id: Id<Tag>,
    pub name: Option<String>,
    #[column(default)]
    pub taggings_count: Option<i32>,
}
crate::ser_model!(Tag);

/// `Tagging`: `belongs_to :taggable, polymorphic: true`. A `SpecialPost` is stored as its base
/// class, `Post`, as Rails' `polymorphic_name` writes it.
#[model(table_name = "taggings")]
#[belongs_to(tag: Tag)]
#[belongs_to(super_tag: Tag, foreign_key = super_tag_id)]
pub struct Tagging {
    pub id: Id<Tagging>,
    pub tag_id: Option<Id<Tag>>,
    pub super_tag_id: Option<Id<Tag>>,
    #[polymorphic(Post, SpecialPost = "Post", SubStiPost = "Post", SubAbstractStiPost)]
    pub taggable: TaggingTaggable,
    pub comment: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(Tagging);

/// `Contract`: `belongs_to :firm, foreign_key: "company_id"`, `belongs_to :developer`.
#[model(table_name = "contracts")]
#[belongs_to(firm: crate::ar::assoc::t2::Firm, foreign_key = company_id)]
#[belongs_to(developer: Developer)]
pub struct Contract {
    pub id: Id<Contract>,
    pub developer_id: Option<Id<Developer>>,
    pub company_id: Option<Id<crate::ar::assoc::t2::Firm>>,
    pub metadata: Option<String>,
    #[column(name = "count")]
    pub count_: Option<i32>,
}
crate::ser_model!(Contract);

// ---- namespaced companies -----------------------------------------------------------------------

/// `store_full_sti_class`: the stored names are the namespaced classes.
#[db_enum]
pub enum WhichNamespaced {
    #[stored("Namespaced::Firm")]
    Firm,
    #[stored("Namespaced::Client")]
    Client,
}

/// `Namespaced::Firm < ::Company`: `has_many :clients, class_name: "Namespaced::Client"`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichNamespaced::Firm]))]
#[has_many(clients: NamespacedClient, foreign_key = firm_id)]
pub struct NamespacedFirm {
    pub id: Id<NamespacedFirm>,
    #[column(name = "type")]
    pub type_: WhichNamespaced,
    pub firm_id: Option<i64>,
    pub name: Option<String>,
}
crate::ser_model!(NamespacedFirm);

/// `Namespaced::Client < ::Company`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichNamespaced::Client]))]
#[belongs_to(firm: NamespacedFirm, foreign_key = firm_id)]
pub struct NamespacedClient {
    pub id: Id<NamespacedClient>,
    #[column(name = "type")]
    pub type_: WhichNamespaced,
    pub firm_id: Option<Id<NamespacedFirm>>,
    pub name: Option<String>,
}
crate::ser_model!(NamespacedClient);

// ---- pirates -------------------------------------------------------------------------------------

/// `Ship`: `validates_presence_of :name`.
#[model(table_name = "ships")]
pub struct DependentShip {
    pub id: Id<DependentShip>,
    #[validate(presence)]
    pub name: Option<String>,
    pub pirate_id: Option<Id<DestructivePirate>>,
}
crate::ser_model!(DependentShip);

/// `DestructivePirate < Pirate`: `has_one :dependent_ship, foreign_key: :pirate_id, dependent: :destroy`.
#[model(table_name = "pirates")]
#[has_one(dependent_ship: DependentShip, foreign_key = pirate_id, dependent = delete)]
pub struct DestructivePirate {
    pub id: Id<DestructivePirate>,
    pub catchphrase: Option<String>,
}
crate::ser_model!(DestructivePirate);

loco_orm::alias!(
    /// Rails' `clients_companies`: the table of `NamespacedClient` joined to its firm.
    pub ClientsCompanies = NamespacedClient as "clients_companies"
);
