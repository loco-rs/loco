//! Unit L1 (D130): models of the batches, async-load and strict-loading ports.
#![allow(missing_docs)]

use crate::ser::Ser;
use loco_orm::prelude::*;

/// `PostWithDefaultScope`: `default_scope { order(:title) }` (`post.rb:279`).
#[model(table = "posts", default_scope = by_title)]
pub struct PostWithDefaultScope {
    pub id: Id<PostWithDefaultScope>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithDefaultScope);

fn by_title(q: Query<PostWithDefaultScope>) -> Query<PostWithDefaultScope> {
    q.order_by(PostWithDefaultScope::title)
}

/// `SpecialPostWithDefaultScope`: `default_scope { where(id: [1, 5, 6]) }` (`post.rb:310`).
#[model(table = "posts", default_scope = special)]
pub struct SpecialPostWithDefaultScope {
    pub id: Id<SpecialPostWithDefaultScope>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(SpecialPostWithDefaultScope);

fn special(q: Query<SpecialPostWithDefaultScope>) -> Query<SpecialPostWithDefaultScope> {
    q.filter(SpecialPostWithDefaultScope::id.in_list([
        Id::new(1),
        Id::new(5),
        Id::new(6),
    ]))
}

/// `PostWithDestroyCallback`: `before_destroy { throw :abort if id == 1 }` (`post.rb:357`).
#[model(table = "posts", hooks)]
pub struct PostWithDestroyCallback {
    pub id: Id<PostWithDestroyCallback>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithDestroyCallback);

impl Hooks for PostWithDestroyCallback {
    fn before_delete(&self) -> Result<()> {
        if *self.id.get() == 1 {
            return Err(Error::aborted::<Self>(Op::Delete));
        }
        Ok(())
    }
}

/// `developers` with both legacy update stamps managed, as Rails' `updated_at` /
/// `updated_on` aliases are (`touch_all` writes both).
#[model(table = "developers")]
pub struct StampedDeveloper {
    pub id: Id<StampedDeveloper>,
    pub name: Option<String>,
    #[timestamp(updated)]
    pub legacy_updated_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(StampedDeveloper);

// ---- posts with their STI subclasses (`post.rb`: `Post`, `SpecialPost`, `StiPost`) ---------

/// The class names stored in `posts.type`.
#[db_enum]
pub enum WhichPost {
    #[stored("Post")]
    Post,
    #[stored("SpecialPost")]
    SpecialPost,
    #[stored("StiPost")]
    StiPost,
}

macro_rules! sti_post {
    ($(#[$m:meta])* $name:ident, $($kind:tt)+) => {
        $(#[$m])*
        pub struct $name {
            pub id: Id<$name>,
            pub author_id: Option<i64>,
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

sti_post! {
    /// The root of the family: `posts` as a table. Rails stores `Post` in `type` for a plain
    /// post, so a row is never the root itself; queries start here.
    #[model(table = "posts", sti(column = type_))]
    PostBase, Option<WhichPost>
}
sti_post! {
    /// `Post`: `type = 'Post'`.
    #[model(table = "posts", sti(column = type_, kinds = [WhichPost::Post]))]
    Post, WhichPost
}
sti_post! {
    /// `SpecialPost < Post`.
    #[model(table = "posts", sti(column = type_, kinds = [WhichPost::SpecialPost]))]
    SpecialPost, WhichPost
}
sti_post! {
    /// `StiPost < Post`.
    #[model(table = "posts", sti(column = type_, kinds = [WhichPost::StiPost]))]
    StiPost, WhichPost
}

/// What a `posts` row is, as Rails' `Post.where(..).to_a` answers.
#[sti_enum(base = PostBase, kind = WhichPost, column = type_)]
pub enum AnyPost {
    #[base]
    Base(PostBase),
    Post(Post),
    SpecialPost(SpecialPost),
    StiPost(StiPost),
}

/// The whole record, as Rails' `assert_equal records` records it.
impl crate::ser::Ser for AnyPost {
    fn ser(&self) -> serde_json::Value {
        match self {
            Self::Base(p) => p.ser(),
            Self::Post(p) => p.ser(),
            Self::SpecialPost(p) => p.ser(),
            Self::StiPost(p) => p.ser(),
        }
    }
}
