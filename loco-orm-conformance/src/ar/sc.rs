//! Unit SC (D193): the models the `default_scoping_test`, `relation_scoping_test` and
//! `inverse_associations_test` remainders need that the shared models do not cover.
#![allow(missing_docs)]

use loco_orm::prelude::*;

use crate::ar::assoc::z1::Comment;

// ---- default scoping -----------------------------------------------------------------------

/// `SpecialPostWithDefaultScope`: `default_scope { where(id: [1, 5, 6]) }` over `posts`, its
/// inheritance column disabled.
#[model(table_name = "posts", default_scope = ids_one_five_six)]
pub struct SpecialPostWithDefaultScope {
    pub id: Id<SpecialPostWithDefaultScope>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(SpecialPostWithDefaultScope);

fn ids_one_five_six(q: Query<SpecialPostWithDefaultScope>) -> Query<SpecialPostWithDefaultScope> {
    q.filter(SpecialPostWithDefaultScope::id.in_list([Id::new(1), Id::new(5), Id::new(6)]))
}

/// `Comment` with `belongs_to :special_post_with_default_scope, foreign_key: :post_id`.
#[model(table_name = "comments")]
#[belongs_to(special_post_with_default_scope: SpecialPostWithDefaultScope, foreign_key = post_id)]
pub struct ScComment {
    pub id: Id<ScComment>,
    pub post_id: Id<SpecialPostWithDefaultScope>,
    pub body: String,
}
crate::ser_model!(ScComment);

/// `ThreadsafeDeveloper`: `def self.default_scope; ..; limit(1); end`.
#[model(table_name = "developers", default_scope = limit_one)]
pub struct ThreadsafeDeveloper {
    pub id: Id<ThreadsafeDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
crate::ser_model!(ThreadsafeDeveloper);

thread_local! {
    /// `Thread.current[:default_scope_delay]`: what this thread does inside the default scope, once.
    static DEFAULT_SCOPE_DELAY: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const { std::cell::Cell::new(None) };
}

impl ThreadsafeDeveloper {
    /// `Thread.current[:default_scope_delay] = delay`.
    pub fn delay_default_scope(delay: impl FnOnce() + 'static) {
        DEFAULT_SCOPE_DELAY.set(Some(Box::new(delay)));
    }
}

fn limit_one(q: Query<ThreadsafeDeveloper>) -> Query<ThreadsafeDeveloper> {
    if let Some(delay) = DEFAULT_SCOPE_DELAY.take() {
        delay();
    }
    q.limit(1)
}

// ---- relation scoping ----------------------------------------------------------------------

impl Comment {
    /// `def self.search_by_type(q); where("#{QUOTED_TYPE} = ?", q); end`.
    #[must_use]
    pub fn search_by_type(q: &str) -> Query<Self> {
        Self::filter(Self::type_.eq(q))
    }
}

/// The class methods of `Comment`, forwarded through a relation of comments
/// (`@welcome.comments.search_by_type(..)`).
pub trait CommentRelation: Sized {
    #[must_use]
    fn search_by_type(self, q: &str) -> Self;
}

impl CommentRelation for Query<Comment> {
    fn search_by_type(self, q: &str) -> Self {
        self.filter(Comment::type_.eq(q))
    }
}

loco_orm::alias!(
    /// Rails' `posts_comments`: the table of `Post` joined a second time through its comments.
    pub PostsComments = crate::ar::assoc::t3::Post as "posts_comments"
);

// ---- default scope with joins (D246) -----------------------------------------------------------

use crate::ar::assoc::{DevelopersProject, Project};
use loco_orm::__private::requery;

/// `DeveloperFilteredOnJoins` (`developer.rb`): `default_scope { joins(:projects).where(projects:
/// { name: "Active Controller" }) }` over `developers`, `projects` through `developers_projects`.
#[model(table_name = "developers", default_scope = filtered_on_joins)]
#[has_many(developers_projects: DevelopersProject, foreign_key = developer_id)]
pub struct DeveloperFilteredOnJoins {
    pub id: Id<DeveloperFilteredOnJoins>,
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
crate::ser_model!(DeveloperFilteredOnJoins);

/// A record Rails read with `SELECT developers.*`: it also carries a `last_name` no stored
/// column backs (always `nil`), which a relation's explicit column list leaves out.
pub struct StarSelect<T>(pub T);

impl<T: crate::ser::Ser> crate::ser::Ser for StarSelect<T> {
    fn ser(&self) -> serde_json::Value {
        let mut v = self.0.ser();
        v["attributes"]["last_name"] = serde_json::Value::Null;
        v
    }
}

fn filtered_on_joins(q: Query<DeveloperFilteredOnJoins>) -> Query<DeveloperFilteredOnJoins> {
    requery(
        q.joins(DeveloperFilteredOnJoins::developers_projects)
            .joins(DevelopersProject::project)
            .filter(Project::name.eq("Active Controller")),
    )
}

// ---- joining a target that has a default scope (D246) ----------------------------------------

/// `Author`: `has_many :categorizations`, `has_many :special_categorizations`.
#[model(table_name = "authors")]
#[has_many(categorizations: ScCategorization, foreign_key = author_id)]
#[has_many(special_categorizations: ScSpecialCategorization, foreign_key = author_id)]
#[has_many(posts_with_default_include: PostWithDefaultInclude, foreign_key = author_id)]
#[has_many(
    comments_on_posts_with_default_include: DefaultIncludeComment,
    through = posts_with_default_include,
    source = comments
)]
#[has_many(posts_with_special_categorizations: PostWithSpecialCategorization, foreign_key = author_id)]
#[has_many(
    thinking_posts: PlainPost,
    foreign_key = author_id,
    scope = |q| q.filter(PlainPost::title.eq("So I was thinking"))
)]
#[has_many(categories: ScCategory, through = categorizations, source = category)]
#[has_many(special_categories: ScCategory, through = special_categorizations, source = category)]
pub struct ScAuthor {
    pub id: Id<ScAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(ScAuthor);

/// `Category`: `has_many :special_categorizations`.
#[model(table_name = "categories")]
#[has_many(special_categorizations: ScSpecialCategorization, foreign_key = category_id)]
pub struct ScCategory {
    pub id: Id<ScCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(ScCategory);

loco_orm::alias!(
    /// Rails' `special_categorizations_categories`: the `categorizations` table read a second time.
    pub SpecialCategorizationsCategories = ScSpecialCategorization as "special_categorizations_categories"
);

/// `Categorization`.
#[model(table_name = "categorizations")]
#[belongs_to(category: ScCategory)]
pub struct ScCategorization {
    pub id: Id<ScCategorization>,
    pub category_id: Option<Id<ScCategory>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i64>,
    pub author_id: Option<Id<ScAuthor>>,
    pub special: Option<bool>,
}
crate::ser_model!(ScCategorization);

fn special_categorizations_only(
    q: Query<ScSpecialCategorization>,
) -> Query<ScSpecialCategorization> {
    q.filter(ScSpecialCategorization::special.eq(true))
}

/// `SpecialCategorization`: `default_scope { where(special: true) }` over `categorizations`.
#[model(table_name = "categorizations", default_scope = special_categorizations_only)]
#[belongs_to(category: ScCategory)]
pub struct ScSpecialCategorization {
    pub id: Id<ScSpecialCategorization>,
    pub category_id: Option<Id<ScCategory>>,
    pub named_category_name: Option<String>,
    pub post_id: Option<i64>,
    pub author_id: Option<Id<ScAuthor>>,
    pub special: Option<bool>,
}
crate::ser_model!(ScSpecialCategorization);

// ---- default scope includes (D246) ---------------------------------------------------------------

use crate::ar::assoc::h1::Project as EagerProject;

macro_rules! eager_developer {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[model(table_name = "developers", default_load = [projects])]
        #[has_and_belongs_to_many(
            projects: EagerProject,
            join_table = "developers_projects",
            foreign_key = "developer_id",
            association_foreign_key = "project_id",
            scope = |q| q.order(EagerProject::id.asc())
        )]
        pub struct $name {
            pub id: Id<$name>,
            pub name: Option<String>,
            #[column(default)]
            pub salary: Option<i32>,
        }
        crate::ser_model!($name);
    };
}

eager_developer!(
    /// `EagerDeveloperWithDefaultScope`: `default_scope { includes(:projects) }`.
    EagerDeveloperWithDefaultScope
);
eager_developer!(
    /// `EagerDeveloperWithClassMethodDefaultScope`: `def self.default_scope; includes(:projects); end`.
    EagerDeveloperWithClassMethodDefaultScope
);
eager_developer!(
    /// `EagerDeveloperWithLambdaDefaultScope`: `default_scope lambda { includes(:projects) }`.
    EagerDeveloperWithLambdaDefaultScope
);
eager_developer!(
    /// `EagerDeveloperWithBlockDefaultScope`: `default_scope { includes(:projects) }`.
    EagerDeveloperWithBlockDefaultScope
);
eager_developer!(
    /// `EagerDeveloperWithCallableDefaultScope`: `default_scope Struct.new(:call).new(includes(:projects))`.
    EagerDeveloperWithCallableDefaultScope
);

/// `PostWithDefaultInclude`: `default_scope { includes(:comments) }`, `has_many :comments`.
#[model(table_name = "posts", default_load = [comments])]
#[has_many(comments: DefaultIncludeComment, foreign_key = post_id)]
pub struct PostWithDefaultInclude {
    pub id: Id<PostWithDefaultInclude>,
    pub author_id: Option<Id<ScAuthor>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithDefaultInclude);

/// `Comment` of a `PostWithDefaultInclude` (`comment.rb`).
#[model(table_name = "comments")]
pub struct DefaultIncludeComment {
    pub id: Id<DefaultIncludeComment>,
    pub post_id: Id<PostWithDefaultInclude>,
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
crate::ser_model!(DefaultIncludeComment);

/// `DeveloperWithIncludes`: `has_many :audit_logs`, `default_scope { includes(:audit_logs) }`.
#[model(table_name = "developers", default_load = [audit_logs])]
#[has_many(audit_logs: ScAuditLog, foreign_key = developer_id)]
pub struct DeveloperWithIncludes {
    pub id: Id<DeveloperWithIncludes>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
crate::ser_model!(DeveloperWithIncludes);

/// `AuditLog`.
#[model(table_name = "audit_logs")]
pub struct ScAuditLog {
    pub id: Id<ScAuditLog>,
    pub message: String,
    pub developer_id: Id<DeveloperWithIncludes>,
}
crate::ser_model!(ScAuditLog);

// ---- a default scope that orders by a referenced table (D246) ---------------------------------

/// The class names stored in the `comments.type` of the references models.
#[db_enum]
pub enum ReferencesCommentKind {
    #[stored("Comment")]
    Comment,
    #[stored("CommentWithDefaultScopeReferencesAssociation")]
    CommentWithDefaultScopeReferencesAssociation,
}

/// `Developer` as the target of `belongs_to :developer`.
#[model(table_name = "developers")]
pub struct ReferencedDeveloper {
    pub id: Id<ReferencedDeveloper>,
    pub name: Option<String>,
}
crate::ser_model!(ReferencedDeveloper);

fn references_developer(
    q: Query<CommentWithDefaultScopeReferencesAssociation>,
) -> Query<CommentWithDefaultScopeReferencesAssociation> {
    // `includes(:developer).order("developers.name").references(:developer)`: the scope joins, and
    // `default_eager_load` reads the developer from that join.
    requery(
        q.left_joins(CommentWithDefaultScopeReferencesAssociation::developer)
            .order(ReferencedDeveloper::name.asc()),
    )
}

/// `CommentWithDefaultScopeReferencesAssociation < Comment`.
#[model(
    table_name = "comments",
    default_scope = references_developer,
    default_eager_load = [developer],
    sti(column = type_, kinds = [ReferencesCommentKind::CommentWithDefaultScopeReferencesAssociation])
)]
#[belongs_to(developer: ReferencedDeveloper, foreign_key = developer_id)]
pub struct CommentWithDefaultScopeReferencesAssociation {
    pub id: Id<CommentWithDefaultScopeReferencesAssociation>,
    pub post_id: Id<PostWithCommentWithDefaultScopeReferencesAssociation>,
    pub body: String,
    #[column(name = "type")]
    pub type_: ReferencesCommentKind,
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
    pub developer_id: Option<Id<ReferencedDeveloper>>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
    pub deleted_at: Option<NaiveDateTime>,
    pub comments: Option<i32>,
    pub company: Option<i32>,
}
impl crate::ser::Ser for CommentWithDefaultScopeReferencesAssociation {
    fn ser(&self) -> serde_json::Value {
        crate::ar::assoc::t3::as_class(self)
    }
}

/// `PostWithCommentWithDefaultScopeReferencesAssociation`: the comments and the first comment.
#[model(table_name = "posts")]
#[has_many(
    comment_with_default_scope_references_associations: CommentWithDefaultScopeReferencesAssociation,
    foreign_key = post_id
)]
#[has_one(first_comment: CommentWithDefaultScopeReferencesAssociation, foreign_key = post_id)]
pub struct PostWithCommentWithDefaultScopeReferencesAssociation {
    pub id: Id<PostWithCommentWithDefaultScopeReferencesAssociation>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(PostWithCommentWithDefaultScopeReferencesAssociation);

// ---- a default scope that joins and filters the joined table (D246) --------------------------

fn special_categorization_scope(
    q: Query<PostWithSpecialCategorization>,
) -> Query<PostWithSpecialCategorization> {
    // `where(type: "PostWithSpecialCategorization").joins(:categorizations).where(categorizations: { special: true })`
    requery(
        q.filter(PostWithSpecialCategorization::type_.eq("PostWithSpecialCategorization"))
            .joins(PostWithSpecialCategorization::categorizations)
            .filter(PostCategorization::special.eq(true)),
    )
}

/// `PostWithSpecialCategorization < Post`: `has_many :categorizations`, a default scope that joins them.
#[model(table_name = "posts", default_scope = special_categorization_scope)]
#[has_many(categorizations: PostCategorization, foreign_key = post_id)]
pub struct PostWithSpecialCategorization {
    pub id: Id<PostWithSpecialCategorization>,
    pub author_id: Option<Id<ScAuthor>>,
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
impl crate::ser::Ser for PostWithSpecialCategorization {
    fn ser(&self) -> serde_json::Value {
        crate::ar::assoc::t3::as_class(self)
    }
}

/// `Post` read with no class of its own (it is retyped through `type`).
#[model(table_name = "posts")]
pub struct PlainPost {
    pub id: Id<PlainPost>,
    pub author_id: Option<Id<ScAuthor>>,
    pub title: String,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(PlainPost);

/// `Categorization` read by its `post_id` and its `category_id`.
#[model(table_name = "categorizations")]
pub struct PostCategorization {
    pub id: Id<PostCategorization>,
    pub category_id: Option<i32>,
    pub named_category_name: Option<String>,
    pub post_id: Option<Id<PostWithSpecialCategorization>>,
    pub author_id: Option<i32>,
    pub special: Option<bool>,
}
crate::ser_model!(PostCategorization);
