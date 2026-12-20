//! Unit L1 (D130): models of the batches, async-load and strict-loading ports.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `PostWithDefaultScope`: `default_scope { order(:title) }` (`post.rb:279`).
#[model(table_name = "posts", default_scope = by_title)]
pub struct PostWithDefaultScope {
    pub id: Id<PostWithDefaultScope>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithDefaultScope);

fn by_title(q: Query<PostWithDefaultScope>) -> Query<PostWithDefaultScope> {
    q.order(PostWithDefaultScope::title)
}

/// `SpecialPostWithDefaultScope`: `default_scope { where(id: [1, 5, 6]) }` (`post.rb:310`).
#[model(table_name = "posts", default_scope = special)]
pub struct SpecialPostWithDefaultScope {
    pub id: Id<SpecialPostWithDefaultScope>,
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
    pub deleted_at: Option<loco_orm::types::NaiveDateTime>,
}
crate::ser_model!(SpecialPostWithDefaultScope);

impl SpecialPostWithDefaultScope {
    /// `scope :unscoped_all, -> { unscoped { all } }`: the typed answer to a scope that leaves the
    /// default scope is a named scope built from `unscoped()` (D3539).
    #[must_use]
    pub fn unscoped_all() -> Query<Self> {
        Self::unscoped()
    }

    /// `scope :authorless, -> { unscoped { where(author_id: 0) } }`.
    #[must_use]
    pub fn authorless() -> Query<Self> {
        Self::unscoped().filter(Self::author_id.eq(0_i64))
    }
}

fn special(q: Query<SpecialPostWithDefaultScope>) -> Query<SpecialPostWithDefaultScope> {
    q.filter(SpecialPostWithDefaultScope::id.in_list([Id::new(1), Id::new(5), Id::new(6)]))
}

/// `PostWithDestroyCallback`: `before_destroy { throw :abort if id == 1 }` (`post.rb:357`).
#[model(table_name = "posts", callbacks)]
pub struct PostWithDestroyCallback {
    pub id: Id<PostWithDestroyCallback>,
    pub author_id: Option<i64>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithDestroyCallback);

impl Callbacks for PostWithDestroyCallback {
    fn before_destroy(&self) -> Result<()> {
        if *self.id.get() == 1 {
            return Err(Error::aborted::<Self>(Op::Delete));
        }
        Ok(())
    }
}

/// `developers` with both legacy update stamps managed, as Rails' `updated_at` /
/// `updated_on` aliases are (`touch_all` writes both).
#[model(table_name = "developers")]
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
    #[model(table_name = "posts", sti(column = type_))]
    #[has_many(comments: PostComment, foreign_key = post_id)]
    PostBase, Option<WhichPost>
}
sti_post! {
    /// `Post`: `type = 'Post'`.
    #[model(table_name = "posts", sti(column = type_, kinds = [WhichPost::Post]))]
    Post, WhichPost
}
sti_post! {
    /// `SpecialPost < Post`.
    #[model(table_name = "posts", sti(column = type_, kinds = [WhichPost::SpecialPost]))]
    SpecialPost, WhichPost
}
sti_post! {
    /// `StiPost < Post`.
    #[model(table_name = "posts", sti(column = type_, kinds = [WhichPost::StiPost]))]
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

// ---- strict loading (`strict_loading_test.rb`): developers and what they own --------------------

/// `Mentor` (`mentor.rb`).
#[model(table_name = "mentors")]
pub struct Mentor {
    pub id: Id<Mentor>,
    pub name: Option<String>,
}
crate::ser_model!(Mentor);

/// `Ship` (`ship.rb`), with a typed `developer_id`.
#[model(table_name = "ships")]
pub struct Ship {
    pub id: Id<Ship>,
    pub name: Option<String>,
    pub pirate_id: Option<i32>,
    pub developer_id: Option<Id<StrictDeveloper>>,
    pub update_only_pirate_id: Option<i32>,
    #[column(default)]
    pub treasures_count: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    pub created_on: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(Ship);

/// `AuditLog` (`audit_log.rb`), with a typed `developer_id`.
#[model(table_name = "audit_logs")]
pub struct AuditLog {
    pub id: Id<AuditLog>,
    pub message: String,
    pub developer_id: Id<StrictDeveloper>,
    pub unvalidated_developer_id: Option<i32>,
}
crate::ser_model!(AuditLog);

/// `Project` (`project.rb`), habtm `developers`.
#[model(table_name = "projects")]
pub struct Project {
    pub id: Id<Project>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(Project);

/// `Developer` with the associations `strict_loading_test.rb` loads: `mentor`, `ship`,
/// `audit_logs` and `projects`. Rails' `strict_loading: true` association option has no
/// counterpart: an association that was not asked for with `includes` has no accessor.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "developers")]
#[belongs_to(mentor: Mentor)]
#[has_one(ship: Ship, foreign_key = developer_id)]
#[has_many(audit_logs: AuditLog, foreign_key = developer_id)]
#[has_and_belongs_to_many(projects: Project, join_table = "developers_projects", foreign_key = "developer_id")]
pub struct StrictDeveloper {
    pub id: Id<StrictDeveloper>,
    pub name: Option<String>,
    pub first_name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<Id<Mentor>>,
    pub legacy_created_at: Option<NaiveDateTime>,
    pub legacy_updated_at: Option<NaiveDateTime>,
    pub legacy_created_on: Option<NaiveDateTime>,
    pub legacy_updated_on: Option<NaiveDateTime>,
}
crate::ser_model!(StrictDeveloper);

/// `Comment` (`comment.rb`), the `comments` of a post (`belongs_to :post`).
#[model(table_name = "comments")]
pub struct PostComment {
    pub id: Id<PostComment>,
    pub post_id: Id<PostBase>,
    pub body: String,
}
crate::ser_model!(PostComment);
