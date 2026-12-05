//! Unit T3: single-table inheritance families the deferred `sti` rows need (D126).
//!
//! `topics` (`Topic`, `Reply`, `SillyReply`), `companies` with associations over its subtypes,
//! `posts` (`Post`, `SpecialPost`, `StiPost`) and the `people`/`memberships` hierarchy. Each
//! family follows T2 (D116): a `#[db_enum]` of class names, a base model with an optional
//! discriminator, one model per subtype and a closed `#[sti_enum]`.
#![allow(missing_docs)]

use crate::ser::Ser;
use loco_orm::prelude::*;
use serde_json::{json, Value};

// ---- topics ----------------------------------------------------------------------------------

#[db_enum]
pub enum TopicKind {
    #[stored("Reply")]
    Reply,
}

macro_rules! topic {
    ($(#[$m:meta])* $name:ident, $($kind:tt)+) => {
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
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
fn yaml_scalar(text: &str) -> String {
    text.strip_prefix("--- ")
        .map(|rest| rest.strip_suffix("\n...\n").or_else(|| rest.strip_suffix('\n')).unwrap_or(rest))
        .unwrap_or(text)
        .to_owned()
}

topic! {
    /// `Topic`: the base class; `has_many :replies, foreign_key: "parent_id"`.
    #[model(table = "topics", sti(column = type_))]
    #[has_many(replies: Reply, foreign_key = parent_id)]
    Topic, Option<TopicKind>
}

topic! {
    /// `Reply < Topic`: `belongs_to :topic, foreign_key: "parent_id", counter_cache: true`.
    #[model(table = "topics", sti(column = type_, kinds = [TopicKind::Reply]))]
    #[belongs_to(topic: Topic, foreign_key = parent_id, counter_cache = replies_count)]
    Reply, TopicKind
}

#[sti_enum(base = Topic, kind = TopicKind, column = type_)]
pub enum AnyTopic {
    #[base]
    Topic(Topic),
    Reply(Reply),
}

impl Ser for AnyTopic {
    fn ser(&self) -> Value {
        json!({ "__class": match self.kind() {
            None => "Topic",
            Some(kind) => loco_orm::__private::DbEnum::as_db(&kind),
        } })
    }
}

/// A record of a hierarchy, named by its stored class (`SpecialPost`), as Rails' `assert_equal`
/// records it.
fn as_class<M: Model>(m: &M) -> Value {
    let mut v = crate::ser::record(m);
    if let Some(class) = v["attributes"]["type"].as_str().map(str::to_owned) {
        v["__record"] = Value::String(class);
    }
    v
}

// ---- authors, posts, comments -----------------------------------------------------------------

/// The class names stored in `posts.type` (`Post` itself is stored by the fixtures).
#[db_enum]
pub enum PostKind {
    #[stored("Post")]
    Post,
    #[stored("SpecialPost")]
    SpecialPost,
    #[stored("StiPost")]
    StiPost,
    #[stored("ConditionalStiPost")]
    ConditionalStiPost,
    #[stored("SubConditionalStiPost")]
    SubConditionalStiPost,
}

/// The class names stored in `comments.type` (`Comment` itself is stored by the fixtures).
#[db_enum]
pub enum CommentKind {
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
#[model(table = "authors")]
#[has_many(posts: Post, foreign_key = author_id)]
#[has_many(special_posts: SpecialPost, foreign_key = author_id)]
#[has_many(very_special_comments: VerySpecialComment, through = posts, source = very_special_comment)]
#[has_many(special_post_comments: Comment, through = special_posts, source = comments)]
#[has_many(special_nonexistent_posts: SpecialPost, foreign_key = author_id,
    scope = |q| q.filter(SpecialPost::body.eq("nonexistent")))]
#[has_many(special_nonexistent_post_comments: Comment, through = special_nonexistent_posts, source = comments,
    scope = |q| q.filter(Comment::post_id.eq(Id::<Post>::new(0))))]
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
    #[model(table = "posts", sti(column = type_))]
    #[belongs_to(author: Author)]
    #[has_many(comments: Comment, foreign_key = post_id)]
    #[has_many(special_comments: SpecialComment, foreign_key = post_id)]
    #[has_one(very_special_comment: VerySpecialComment, foreign_key = post_id)]
    #[has_and_belongs_to_many(
        special_categories: SpecialCategory,
        join_table = "categories_posts",
        association_foreign_key = "category_id"
    )]
    Post, Option<PostKind>
}

post! {
    /// `SpecialPost < Post`.
    #[model(table = "posts", sti(column = type_, kinds = [PostKind::SpecialPost]))]
    #[belongs_to(author: Author)]
    #[has_many(comments: Comment, foreign_key = post_id)]
    SpecialPost, PostKind
}

post! {
    /// `StiPost < Post`: `has_one :special_comment`.
    #[model(table = "posts", sti(column = type_, kinds = [PostKind::StiPost]))]
    #[belongs_to(author: Author)]
    #[has_one(special_comment: SpecialComment, foreign_key = post_id)]
    StiPost, PostKind
}

post! {
    /// `ConditionalStiPost < Post`: `default_scope { where(title: "Untitled") }`.
    #[model(
        table = "posts",
        default_scope = untitled,
        sti(column = type_, kinds = [PostKind::ConditionalStiPost, PostKind::SubConditionalStiPost])
    )]
    ConditionalStiPost, PostKind
}

fn untitled(q: Query<ConditionalStiPost>) -> Query<ConditionalStiPost> {
    q.filter(ConditionalStiPost::title.eq("Untitled"))
}

post! {
    /// `SubConditionalStiPost < ConditionalStiPost`: the same default scope.
    #[model(
        table = "posts",
        default_scope = sub_untitled,
        sti(column = type_, kinds = [PostKind::SubConditionalStiPost])
    )]
    SubConditionalStiPost, PostKind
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
                    _ => Value::Null,
                };
                v["attributes"]["label"] = label;
                v
            }
        }
    };
}

comment! {
    /// `Comment`: `belongs_to :post`.
    #[model(table = "comments", sti(column = type_))]
    #[belongs_to(post: Post)]
    Comment, Option<CommentKind>
}

comment! {
    /// `SpecialComment < Comment` (`SubSpecialComment < SpecialComment` is a descendant).
    #[model(
        table = "comments",
        default_scope = not_deleted,
        sti(column = type_, kinds = [CommentKind::SpecialComment, CommentKind::SubSpecialComment])
    )]
    #[belongs_to(post: Post)]
    SpecialComment, CommentKind
}

/// `default_scope { where(deleted_at: nil) }`.
fn not_deleted(q: Query<SpecialComment>) -> Query<SpecialComment> {
    q.filter(SpecialComment::deleted_at.is_null())
}

comment! {
    /// `VerySpecialComment < Comment`.
    #[model(table = "comments", sti(column = type_, kinds = [CommentKind::VerySpecialComment]))]
    #[belongs_to(post: Post)]
    VerySpecialComment, CommentKind
}

comment! {
    /// `SpecialComment` with `has_one :author, through: :post` (`comment.rb`).
    #[model(
        table = "comments",
        sti(column = type_, kinds = [CommentKind::SpecialComment, CommentKind::SubSpecialComment])
    )]
    #[belongs_to(post: Post)]
    #[has_one(author: Author, through = post, source = author)]
    AuthoredSpecialComment, CommentKind
}

// ---- categories --------------------------------------------------------------------------------

#[db_enum]
pub enum CategoryKind {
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
    /// `Category`.
    #[model(table = "categories", sti(column = type_))]
    Category, Option<CategoryKind>
}

category! {
    /// `SpecialCategory < Category`.
    #[model(table = "categories", sti(column = type_, kinds = [CategoryKind::SpecialCategory]))]
    SpecialCategory, CategoryKind
}

// ---- developers, projects ----------------------------------------------------------------------

#[db_enum]
pub enum ProjectKind {
    #[stored("SpecialProject")]
    SpecialProject,
}

/// `Developer`: `has_and_belongs_to_many :projects` and `:special_projects`.
#[model(table = "developers")]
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
    #[model(table = "projects", sti(column = type_))]
    #[has_and_belongs_to_many(developers: Developer, join_table = "developers_projects")]
    Project, Option<ProjectKind>
}

project! {
    /// `SpecialProject < Project`.
    #[model(table = "projects", sti(column = type_, kinds = [ProjectKind::SpecialProject]))]
    #[has_and_belongs_to_many(developers: Developer, join_table = "developers_projects")]
    SpecialProject, ProjectKind
}
