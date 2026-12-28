//! Unit E4 models (D174): the eager-loading remainder (`eager_test.rb`).
//!
//! Each struct is the Rails model restricted to what a port reads, over the same table as the
//! generated skeleton.
use super::{f1, t3};
use loco_orm::prelude::*;

/// `Post` with `has_one :last_comment, -> { order("id desc") }, class_name: "Comment"`.
#[model(table_name = "posts")]
#[has_one(last_comment: t3::Comment, foreign_key = post_id, scope = |q| q.order(t3::Comment::id.desc()))]
pub struct LastPost {
    pub id: Id<LastPost>,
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
crate::ser_model!(LastPost);

/// `Author` with `has_one :post`.
#[model(table_name = "authors")]
#[has_one(post: f1::Post, foreign_key = author_id)]
pub struct PostAuthor {
    pub id: Id<PostAuthor>,
    pub name: String,
}
crate::ser_model!(PostAuthor);

/// `Pirate`: `has_many :mateys, foreign_key: :pirate_id`, `has_one :attacker_matey,
/// foreign_key: :target_id, class_name: "Matey"`.
#[model(table_name = "pirates")]
#[has_many(mateys: Matey, foreign_key = pirate_id)]
#[has_one(attacker_matey: Matey, foreign_key = target_id)]
pub struct Pirate {
    pub id: Id<Pirate>,
}
crate::ser_model!(Pirate);

/// `Matey`: a table with no primary key.
#[model(table_name = "mateys", primary_key = none)]
pub struct Matey {
    pub pirate_id: Option<i64>,
    pub target_id: Option<i64>,
    pub weight: Option<i32>,
}
crate::ser_model!(Matey);

/// `Person`: `has_many :references`, `has_one :favorite_reference, -> { where favorite: true }`,
/// `has_many :jobs, through: :references`.
#[model(table_name = "people")]
#[has_many(references: Reference, foreign_key = person_id)]
#[has_one(favorite_reference: Reference, foreign_key = person_id, scope = |q| q.filter(Reference::favorite.eq(true)))]
#[has_many(jobs: Job, through = references, source = job)]
pub struct Person {
    pub id: Id<Person>,
    pub first_name: String,
}
crate::ser_model!(Person);

/// `Job`: `belongs_to :ideal_reference, class_name: "Reference"`.
#[model(table_name = "jobs")]
#[belongs_to(ideal_reference: Reference, foreign_key = ideal_reference_id)]
pub struct Job {
    pub id: Id<Job>,
    pub ideal_reference_id: Option<Id<Reference>>,
}
crate::ser_model!(Job);

/// `Reference`: `belongs_to :person`, `belongs_to :job`.
#[model(table_name = "references")]
#[belongs_to(person: Person, foreign_key = person_id)]
#[belongs_to(job: Job, foreign_key = job_id)]
pub struct Reference {
    pub id: Id<Reference>,
    pub person_id: Option<Id<Person>>,
    pub job_id: Option<Id<Job>>,
    pub favorite: Option<bool>,
    #[column(default)]
    pub lock_version: Option<i32>,
}
crate::ser_model!(Reference);

/// `Author` with `has_one :post_about_thinking_with_last_comment, -> { where("posts.title like
/// '%thinking%'").includes(:last_comment) }`: the `includes` is the explicit `.includes(..)` of a
/// port, so the relation is the filtered `has_one`.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "authors")]
#[has_one(post_about_thinking: LastPost, foreign_key = author_id, scope = |q| q.filter(LastPost::title.like("%thinking%")))]
#[has_one(
    post_about_thinking_with_last_comment: LastPost,
    foreign_key = author_id,
    scope = |q| q.filter(LastPost::title.like("%thinking%")).includes(LastPost::last_comment)
)]
pub struct ThinkingAuthor {
    pub id: Id<ThinkingAuthor>,
    pub name: String,
}
crate::ser_model!(ThinkingAuthor);

/// `Firm` over `companies`: `has_many :clients_using_primary_key, primary_key: "name",
/// foreign_key: "firm_name"` and `has_one :account_using_primary_key, -> { order("id") },
/// primary_key: "firm_id"`.
#[model(table_name = "companies")]
#[has_many(clients_using_primary_key: crate::ar::assoc::e3::PkClient, foreign_key = firm_name, primary_key = name)]
#[has_one(account_using_primary_key: crate::ar::assoc::Account, foreign_key = firm_id, primary_key = firm_id, scope = |q| q.order(crate::ar::assoc::Account::id))]
pub struct FirmPk {
    pub id: Id<FirmPk>,
    pub firm_id: Option<i64>,
    pub name: Option<String>,
}
crate::ser_model!(FirmPk);

/// `Post` with `has_many :comments`, `belongs_to :author` and `has_and_belongs_to_many
/// :categories`, the three relations `includes: [:comments, :author, :categories]` reads.
#[model(table_name = "posts")]
#[has_many(comments: t3::Comment, foreign_key = post_id)]
#[belongs_to(author: f1::Author)]
#[has_and_belongs_to_many(categories: crate::ar::assoc::s1::Category, join_table = "categories_posts", foreign_key = "post_id", association_foreign_key = "category_id")]
pub struct MultiPost {
    pub id: Id<MultiPost>,
    pub author_id: Option<Id<f1::Author>>,
    pub title: String,
}
crate::ser_model!(MultiPost);

/// `Person` with `has_many :readers` and `has_many :posts, through: :readers`.
#[model(table_name = "people")]
#[has_many(readers: f1::Reader, foreign_key = person_id)]
#[has_many(posts: f1::Post, through = readers, source = post)]
pub struct ReaderPerson {
    pub id: Id<ReaderPerson>,
    pub first_name: String,
}
crate::ser_model!(ReaderPerson);

/// An `Account` as Rails reads it: the table also has the one column named `"a" * max_identifier_length`
/// (64 on SQLite, 63 on PostgreSQL) that `Account` does not list, always NULL.
pub struct WideAccount<'a>(pub &'a super::Account);

impl crate::ser::Ser for WideAccount<'_> {
    fn ser(&self) -> serde_json::Value {
        let mut v = crate::ser::Ser::ser(self.0);
        let width = match crate::oracle::Dialect::current() {
            crate::oracle::Dialect::Sqlite => 64,
            crate::oracle::Dialect::Postgres => 63,
        };
        v["attributes"][&"a".repeat(width)] = serde_json::Value::Null;
        v
    }
}
