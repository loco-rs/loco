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
                let mut v = crate::ser::record(self);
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
        crate::ser_model!($name);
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
    Post, Option<PostKind>
}

post! {
    /// `SpecialPost < Post`.
    #[model(table = "posts", sti(column = type_, kinds = [PostKind::SpecialPost]))]
    #[belongs_to(author: Author)]
    #[has_many(comments: Comment, foreign_key = post_id)]
    SpecialPost, PostKind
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
        crate::ser_model!($name);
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
        sti(column = type_, kinds = [CommentKind::SpecialComment, CommentKind::SubSpecialComment])
    )]
    #[belongs_to(post: Post)]
    SpecialComment, CommentKind
}

comment! {
    /// `VerySpecialComment < Comment`.
    #[model(table = "comments", sti(column = type_, kinds = [CommentKind::VerySpecialComment]))]
    #[belongs_to(post: Post)]
    VerySpecialComment, CommentKind
}
