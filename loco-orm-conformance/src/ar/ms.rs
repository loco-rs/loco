//! Unit MS (D247): models of the partial-select, grouped-select and CTE-merge rows.
#![allow(missing_docs, non_upper_case_globals)]

use loco_orm::prelude::*;

/// `Firm` (`company.rb`) with `has_many :clients_grouped_by_firm_id` and `:clients_grouped_by_name`: the
/// `Client` family of `companies`, by `firm_id`.
#[model(table_name = "companies")]
#[has_many(clients: MsClient, foreign_key = firm_id, scope = |q| q.filter(MsClient::type_.in_list([
    "Client", "SpecialClient", "LargeClient", "VerySpecialClient",
].map(str::to_owned))))]
// `-> { group("firm_id").select("firm_id") }` and `-> { group("name").select("name") }`, but the select (D6402).
#[has_many(clients_grouped_by_firm_id: MsClient, foreign_key = firm_id, scope = |q| q.filter(MsClient::type_.in_list([
    "Client", "SpecialClient", "LargeClient", "VerySpecialClient",
].map(str::to_owned))).group(MsClient::firm_id).records())]
#[has_many(clients_grouped_by_name: MsClient, foreign_key = firm_id, scope = |q| q.filter(MsClient::type_.in_list([
    "Client", "SpecialClient", "LargeClient", "VerySpecialClient",
].map(str::to_owned))).group(MsClient::name).records())]
pub struct MsFirm {
    pub id: Id<MsFirm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(MsFirm);

/// `Client < Company`.
#[model(table_name = "companies")]
#[belongs_to(firm: MsFirm)]
pub struct MsClient {
    pub id: Id<MsClient>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<MsFirm>>,
    pub name: Option<String>,
}
crate::ser_model!(MsClient);

/// `Author`: `has_many :popular_grouped_posts, -> { includes(:comments).group("type")
/// .having("SUM(legacy_comments_count) > 1").select("type") }`, but the select (D6402); a group has no comments to include.
#[model(table_name = "authors")]
#[has_many(posts: MsPost, foreign_key = author_id)]
#[has_many(popular_grouped_posts: MsPost, foreign_key = author_id, scope = |q| q.group(MsPost::type_)
    .having(loco_orm::sql::sum(MsPost::legacy_comments_count).gt(1_i64)).records())]
pub struct MsAuthor {
    pub id: Id<MsAuthor>,
    pub name: String,
}
crate::ser_model!(MsAuthor);

/// `Post`: the columns the grouped and partial reads name.
#[model(table_name = "posts")]
#[belongs_to(author: MsAuthor)]
#[has_many(comments: MsComment, foreign_key = post_id)]
pub struct MsPost {
    pub id: Id<MsPost>,
    pub author_id: Option<Id<MsAuthor>>,
    pub title: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    #[column(default)]
    pub legacy_comments_count: Option<i32>,
    #[column(default)]
    pub tags_count: Option<i32>,
}
crate::ser_model!(MsPost);

/// `Comment`: `post.comments.select(:id, :body)`.
#[model(table_name = "comments")]
#[belongs_to(post: MsPost)]
pub struct MsComment {
    pub id: Id<MsComment>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub post_id: Option<Id<MsPost>>,
    pub body: Option<String>,
}
crate::ser_model!(MsComment);

/// `Developer` with `has_and_belongs_to_many :projects`.
#[model(table_name = "developers")]
#[has_and_belongs_to_many(projects: MsProject, join_table = "developers_projects",
    foreign_key = "developer_id", association_foreign_key = "project_id")]
pub struct MsDeveloper {
    pub id: Id<MsDeveloper>,
    pub name: Option<String>,
    #[column(default)]
    pub salary: Option<i32>,
}
crate::ser_model!(MsDeveloper);

/// `Project`.
#[model(table_name = "projects")]
#[has_and_belongs_to_many(developers: MsDeveloper, join_table = "developers_projects",
    foreign_key = "project_id", association_foreign_key = "developer_id")]
// `-> { group("developers.salary").having("SUM(salary) > 10000").select("SUM(salary) as salary") }`, but the select
#[has_and_belongs_to_many(well_paid_salary_groups: MsDeveloper, join_table = "developers_projects",
    foreign_key = "project_id", association_foreign_key = "developer_id",
    scope = |q| q.group(MsDeveloper::salary)
        .having(loco_orm::sql::sum(MsDeveloper::salary).gt(10_000_i64)).records())]
pub struct MsProject {
    pub id: Id<MsProject>,
    pub name: Option<String>,
}
crate::ser_model!(MsProject);

/// `popular_posts`: the common table both `Post.with(popular_posts: ..)` calls of
/// `merging_test.rb:393` name, with two different definitions.
#[model(table_name = "popular_posts")]
pub struct MsPopularPosts {
    #[primary_key]
    pub id: Id<crate::ar::rq::RqPost>,
    pub tags_count: Option<i32>,
    pub legacy_comments_count: Option<i32>,
}

/// The derived table `subquery` of `Post.select(:join).from(Post.select("id AS join"))`
/// (`relation_test.rb:313`): one column the posts do not have.
#[model(table_name = "subquery")]
pub struct MsJoined {
    #[primary_key]
    #[column(name = "join")]
    pub join_id: Id<MsPost>,
}

/// The derived table `grouped_comments` of `Comment.from(relation, "grouped_comments")`
/// (`relations_test.rb:239`): the counts per type, under a name the comments do not have.
#[model(table_name = "grouped_comments")]
pub struct MsGroupedComment {
    #[primary_key]
    pub post_count: i64,
    #[column(name = "type")]
    pub type_: Option<String>,
}

/// `Company` with `alias_attribute :new_name, :name` (`company.rb`): the alias is a second const of
/// the column.
#[model(table_name = "companies")]
pub struct MsCompany {
    pub id: Id<MsCompany>,
    pub name: Option<String>,
}
crate::ser_model!(MsCompany);

impl MsCompany {
    /// `alias_attribute :new_name, :name`.
    pub const new_name: ms_company::name = ms_company::name;
}

/// `Category` (`category.rb`): `has_and_belongs_to_many :posts_grouped_by_title,
/// -> { group("title").select("title") }, class_name: "Post"`, but the select.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(posts: MsPost, join_table = "categories_posts",
    foreign_key = "category_id", association_foreign_key = "post_id")]
#[has_and_belongs_to_many(posts_grouped_by_title: MsPost, join_table = "categories_posts",
    foreign_key = "category_id", association_foreign_key = "post_id",
    scope = |q| q.group(MsPost::title).records())]
pub struct MsCategory {
    pub id: Id<MsCategory>,
    pub name: String,
}
crate::ser_model!(MsCategory);
