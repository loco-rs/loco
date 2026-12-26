//! Unit JS (D214): aliases and models for `eager_load_as` over a table the query reads twice,
//! and for relation scopes that join. `includes(..).where(..)` of a Rails scope is approximated
//! by a typed `left_joins` plus a condition on the joined table (D121 ruling 5); `has_many
//! :posts_with_no_comments` reads `left_joins(comments).filter(comments.id is null)`.
#![allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#![allow(missing_docs)]

use loco_orm::prelude::*;

use crate::ar::hm::HmTopic;

/// `Citation` (`citation.rb`): `has_many :citations`, the rows whose `citation_id` is this one.
#[model(table_name = "citations")]
#[has_many(citations: JsCitation, foreign_key = citation_id)]
pub struct JsCitation {
    pub id: Id<JsCitation>,
    pub book1_id: Option<i64>,
    pub book2_id: Option<i64>,
    pub citation_id: Option<Id<JsCitation>>,
}
crate::ser_model!(JsCitation);

loco_orm::alias!(
    /// Rails' `citations_citations`.
    pub CitationsCitations = JsCitation as "citations_citations"
);
loco_orm::alias!(
    /// Rails' `replies_topics`.
    pub RepliesTopics = HmTopic as "replies_topics"
);

/// `Post` (`posts`) with `has_many :comments` and the skimmers-or-not readers (`post.rb`).
#[model(table_name = "posts")]
#[has_many(comments: crate::ar::assoc::k1::Comment, foreign_key = post_id)]
#[has_many(lazy_readers_skimmers_or_not: crate::ar::assoc::t4::LazyReader, foreign_key = post_id,
    scope = |q| q.rewhere(crate::ar::assoc::t4::LazyReader::skimmer.in_list([true, false])))]
pub struct JsPost {
    pub id: Id<JsPost>,
    pub author_id: Option<Id<JsAuthor>>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(JsPost);

/// `Author` (`author.rb`): `posts_with_no_comments_2` joins the comments in its scope
/// (`-> { left_joins(:comments).where("comments.id": nil) }`; `posts_with_no_comments` reads the same
/// rows through `includes` and `where("comments.id" => nil)`), and the readers through it.
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "authors")]
#[has_many(posts: JsPost, foreign_key = author_id)]
#[has_many(posts_with_no_comments: JsPost, foreign_key = author_id,
    scope = |q| q.left_joins(JsPost::comments).filter(crate::ar::assoc::k1::Comment::id.is_null()))]
#[has_many(posts_with_no_comments_2: JsPost, foreign_key = author_id,
    scope = |q| q.left_joins(JsPost::comments).filter(crate::ar::assoc::k1::Comment::id.is_null()))]
#[has_many(lazy_readers_skimmers_or_not_2: crate::ar::assoc::t4::LazyReader,
    through = posts_with_no_comments, source = lazy_readers_skimmers_or_not)]
#[has_many(comments_for_first_author: crate::ar::assoc::k1::Comment, through = posts, source = comments,
    scope = |q| q.joins(crate::ar::assoc::k1::Comment::post)
        .filter(crate::ar::assoc::k1::Post::author_id.eq(Id::new(1))))]
#[has_many(lazy_readers_skimmers_or_not_3: crate::ar::assoc::t4::LazyReader,
    through = posts_with_no_comments_2, source = lazy_readers_skimmers_or_not)]
pub struct JsAuthor {
    pub id: Id<JsAuthor>,
    pub name: String,
    pub author_address_id: Option<i64>,
    pub author_address_extra_id: Option<i64>,
    pub organization_id: Option<String>,
    pub owned_essay_id: Option<String>,
    pub published_author_id: Option<i32>,
}
crate::ser_model!(JsAuthor);

/// `User` (`user.rb`): `has_one :family_tree, -> { where(token: nil) }`, `has_one :family, through:
/// :family_tree` and `has_many :family_members, through: :family, source: :members` (the
/// `family_trees` table is read twice and both reads carry the scope).
#[allow(
    clippy::too_long_first_doc_paragraph,
    reason = "the doc comment is a single sentence quoting the Rails construct this item ports; splitting it would break the quotation"
)]
#[model(table_name = "users")]
#[has_one(family_tree: JsFamilyTree, foreign_key = member_id,
    scope = |q| q.filter(JsFamilyTree::token.is_null()))]
#[has_one(family: JsFamily, through = family_tree, source = family)]
#[has_many(family_members: JsUser, through = family, source = members)]
pub struct JsUser {
    pub id: Id<JsUser>,
    pub token: Option<String>,
    pub auth_token: Option<String>,
    pub password_digest: Option<String>,
    pub recovery_password_digest: Option<String>,
    #[timestamp(created)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(JsUser);

/// `Family` (`family.rb`): `has_many :family_trees, -> { where(token: nil) }` and `members` through it.
#[model(table_name = "families")]
#[has_many(family_trees: JsFamilyTree, foreign_key = family_id,
    scope = |q| q.filter(JsFamilyTree::token.is_null()))]
#[has_many(members: JsUser, through = family_trees, source = member)]
pub struct JsFamily {
    pub id: Id<JsFamily>,
}
crate::ser_model!(JsFamily);

/// `FamilyTree` (`family_tree.rb`).
#[model(table_name = "family_trees")]
#[belongs_to(member: JsUser, foreign_key = member_id)]
#[belongs_to(family: JsFamily)]
pub struct JsFamilyTree {
    pub id: Id<JsFamilyTree>,
    pub family_id: Option<Id<JsFamily>>,
    pub member_id: Option<Id<JsUser>>,
    pub token: Option<String>,
}
crate::ser_model!(JsFamilyTree);

use crate::ar::assoc::t2::WhichCompany;
use crate::ser::Ser;
use serde_json::{json, Value};

/// `Firm < Company` with `has_many :clients, -> { order "id" }`.
#[model(table_name = "companies", sti(column = type_, kinds = [WhichCompany::Firm]))]
#[has_many(clients: JsClient, foreign_key = firm_id, scope = |q| q.order(JsClient::id))]
pub struct JsFirm {
    pub id: Id<JsFirm>,
    #[column(name = "type")]
    pub type_: WhichCompany,
    pub firm_id: Option<i64>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}

/// `Client < Company`: the rows `Firm#clients` reads (`firm_id` is the key).
#[model(
    table_name = "companies",
    alias_attribute(new_name = "name"),
    sti(column = type_, kinds = [WhichCompany::Client, WhichCompany::VerySpecialClient])
)]
pub struct JsClient {
    pub id: Id<JsClient>,
    #[column(name = "type")]
    pub type_: WhichCompany,
    pub firm_id: Option<Id<JsFirm>>,
    pub firm_name: Option<String>,
    pub name: Option<String>,
    pub client_of: Option<i64>,
    #[column(default)]
    pub rating: Option<i64>,
    pub account_id: Option<i32>,
    #[column(default)]
    pub description: Option<String>,
    #[column(default)]
    pub status: Option<i32>,
}

fn company_row<M: loco_orm::Model>(m: &M, class: &str) -> Value {
    let mut v = crate::ser::record(m);
    v["__record"] = json!(class);
    v["attributes"]["metadata"] = Value::Null;
    v
}

impl Ser for JsFirm {
    fn ser(&self) -> Value {
        company_row(self, "Firm")
    }
}

impl Ser for JsClient {
    fn ser(&self) -> Value {
        company_row(self, "Client")
    }
}

loco_orm::alias!(
    /// Rails' `clients` (the alias a `where("clients.new_name": ..)` reference names).
    pub Clients = JsClient as "clients"
);

/// `Comment.label` (`comment.rb`: `enum :label, [:default, :child]`).
#[db_enum(int)]
pub enum WhichLabel {
    Default = 0,
    Child = 1,
}

/// `Comment` (`comment.rb`): `has_many :children` and `belongs_to :parent, counter_cache: :children_count`.
#[model(table_name = "comments")]
#[has_many(children: JsComment, foreign_key = parent_id)]
#[belongs_to(parent: JsComment, foreign_key = parent_id, counter_cache = children_count)]
pub struct JsComment {
    pub id: Id<JsComment>,
    pub post_id: Option<i64>,
    pub body: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub label: Option<WhichLabel>,
    #[column(default)]
    pub tags_count: Option<i32>,
    #[column(default)]
    pub children_count: Option<i32>,
    pub parent_id: Option<Id<JsComment>>,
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
impl Ser for JsComment {
    /// `ser::record` prints the integer enum `label` by name, as Rails does.
    fn ser(&self) -> Value {
        let mut v = crate::ser::record(self);
        v["__record"] = json!("Comment");
        v
    }
}

loco_orm::alias!(
    /// Rails' `children`: the comments table read as the children of a comment.
    pub ChildComments = JsComment as "children"
);

loco_orm::alias!(
    /// Rails' `clients_using_primary_keys_companies`: the clients of a firm read through its `name`.
    pub ClientsUsingPrimaryKeysCompanies = crate::ar::assoc::e3::PkClient as "clients_using_primary_keys_companies"
);

/// The class names stored in `projects.type` (`SpecialProject < Project`).
#[db_enum]
pub enum WhichProject {
    #[stored("SpecialProject")]
    SpecialProject,
}

/// `Project` (`project.rb`).
#[model(table_name = "projects")]
pub struct JsProject {
    pub id: Id<JsProject>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(JsProject);

/// `SpecialProject < Project`: its `type` test is part of every read of it.
#[model(table_name = "projects", sti(column = type_, kinds = [WhichProject::SpecialProject]))]
pub struct JsSpecialProject {
    pub id: Id<JsSpecialProject>,
    pub name: Option<String>,
    #[column(name = "type")]
    pub type_: WhichProject,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(JsSpecialProject);

/// `Developer` (`developer.rb`): `has_and_belongs_to_many :projects` and `:special_projects`
/// (the same join table, the second read through the STI subclass).
#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: JsProject, join_table = "developers_projects", foreign_key = "developer_id", association_foreign_key = "project_id")]
#[has_and_belongs_to_many(
    special_projects: JsSpecialProject,
    join_table = "developers_projects",
    foreign_key = "developer_id",
    association_foreign_key = "project_id"
)]
pub struct JsDeveloper {
    pub id: Id<JsDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
    pub firm_id: Option<i64>,
    pub mentor_id: Option<i32>,
}
crate::ser_model!(JsDeveloper);
