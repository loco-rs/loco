//! Unit C2 models (D128): collection writes over `has_many :through`. Each struct is the Rails
//! class restricted to what a port writes through, over the table of the generated skeleton.
//! `dependent: :destroy` is `dependent = delete` (each join row through its own delete).
#![allow(missing_docs)]

use super::h1::Developer;
use loco_orm::prelude::*;

/// `Company`: `has_many :contracts`, `has_many :developers, through: :contracts`.
#[model(table_name = "companies")]
#[has_many(contracts: CContract, foreign_key = company_id)]
#[has_many(developers: Developer, through = contracts, source = developer)]
pub struct CCompany {
    pub id: Id<CCompany>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(CCompany);

/// `Contract`: the join of a company and a developer.
#[model(table_name = "contracts")]
#[belongs_to(developer: Developer)]
#[belongs_to(company: CCompany)]
pub struct CContract {
    pub id: Id<CContract>,
    pub developer_id: Option<Id<Developer>>,
    pub company_id: Option<Id<CCompany>>,
    pub metadata: Option<String>,
    #[column(name = "count", default)]
    pub count_: Option<i32>,
}
crate::ser_model!(CContract);

/// A `jobs` row.
#[model(table_name = "jobs")]
pub struct CJob {
    pub id: Id<CJob>,
    pub ideal_reference_id: Option<i32>,
}
crate::ser_model!(CJob);

/// `Reference`: `belongs_to :person`, `belongs_to :job`.
#[model(table_name = "references")]
#[belongs_to(job: CJob, foreign_key = job_id)]
pub struct CReference {
    pub id: Id<CReference>,
    pub person_id: Option<i32>,
    pub job_id: Option<Id<CJob>>,
    pub favorite: Option<bool>,
    /// Rails' `Reference` is optimistically locked (`lock_version` is in the schema): its
    /// `update_all` moves the version.
    #[column(default)]
    #[lock_version]
    pub lock_version: Option<i32>,
}
crate::ser_model!(CReference);

/// `Person` with the three `jobs_with_dependent_*` through relations and the plain `jobs`.
#[model(table_name = "people")]
#[has_many(references: CReference, foreign_key = person_id)]
#[has_many(jobs: CJob, through = references, source = job)]
#[has_many(jobs_with_dependent_destroy: CJob, through = references, source = job, dependent = delete)]
#[has_many(jobs_with_dependent_delete_all: CJob, through = references, source = job, dependent = delete_all)]
#[has_many(jobs_with_dependent_nullify: CJob, through = references, source = job, dependent = nullify)]
pub struct CPerson {
    pub id: Id<CPerson>,
    pub first_name: String,
    pub comments: Option<String>,
    #[column(default)]
    pub lock_version: i32,
    #[column(default)]
    pub insures: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(CPerson);

/// `PersonWithDependentNullifyJobs` (`person.rb:63`): `has_many :jobs, through: :references,
/// dependent: :nullify`.
#[model(table_name = "people")]
#[has_many(references: CReference, foreign_key = person_id)]
#[has_many(jobs: CJob, through = references, source = job, dependent = nullify)]
pub struct CPersonNullify {
    pub id: Id<CPersonNullify>,
    pub first_name: String,
    #[column(default)]
    pub lock_version: i32,
    #[column(default)]
    pub insures: i32,
    #[timestamp(created)]
    pub created_at: NaiveDateTime,
    #[timestamp(updated)]
    pub updated_at: NaiveDateTime,
}
crate::ser_model!(CPersonNullify);

use super::t1::hmt::Person as FullPerson;

/// `Post` with `has_many :people, through: :readers` reaching the whole `Person` row.
#[model(table_name = "posts")]
#[has_many(readers: CReader, foreign_key = post_id)]
#[has_many(people: FullPerson, through = readers, source = person)]
pub struct CPost {
    pub id: Id<CPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(CPost);

#[model(table_name = "readers")]
#[belongs_to(post: CPost)]
#[belongs_to(person: FullPerson)]
pub struct CReader {
    pub id: Id<CReader>,
    pub post_id: Id<CPost>,
    pub person_id: Id<FullPerson>,
    #[column(default)]
    pub skimmer: Option<bool>,
}
crate::ser_model!(CReader);

/// `Category`: `has_and_belongs_to_many :post_with_conditions, -> { where(title: "Yet Another
/// Testing Title") }, class_name: "Post"`.
#[model(table_name = "categories")]
#[has_and_belongs_to_many(
    post_with_conditions: CHPost,
    join_table = "categories_posts",
    foreign_key = "category_id",
    association_foreign_key = "post_id",
    scope = |q| q.filter(CHPost::title.eq("Yet Another Testing Title"))
)]
pub struct CCategory {
    pub id: Id<CCategory>,
    pub name: String,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub categorizations_count: Option<i32>,
}
crate::ser_model!(CCategory);

/// A `posts` row reached through a habtm.
#[model(table_name = "posts")]
pub struct CHPost {
    pub id: Id<CHPost>,
    pub title: String,
    pub body: String,
}
crate::ser_model!(CHPost);

/// `Firm` with `has_many :clients, dependent: :destroy` (`dependent = delete`).
#[model(table_name = "companies")]
#[has_many(
    clients: C2Client,
    foreign_key = firm_id,
    dependent = delete,
    scope = |q| q.filter(C2Client::type_.eq("Client")).order(C2Client::id)
)]
pub struct C2Firm {
    pub id: Id<C2Firm>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub name: Option<String>,
}
crate::ser_model!(C2Firm);

/// A `Client` row.
#[model(table_name = "companies")]
#[belongs_to(firm: C2Firm)]
pub struct C2Client {
    pub id: Id<C2Client>,
    #[column(name = "type")]
    pub type_: Option<String>,
    pub firm_id: Option<Id<C2Firm>>,
    pub name: Option<String>,
    #[column(default)]
    pub description: Option<String>,
}
crate::ser_model!(C2Client);

/// `Invoice` with `has_many :line_items`.
#[model(table_name = "invoices")]
#[has_many(line_items: C2LineItem, foreign_key = invoice_id)]
pub struct C2Invoice {
    pub id: Id<C2Invoice>,
    #[column(default)]
    pub balance: Option<i32>,
    #[timestamp(updated)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(C2Invoice);

/// `LineItem`: `belongs_to :invoice`.
#[model(table_name = "line_items")]
#[belongs_to(invoice: C2Invoice)]
pub struct C2LineItem {
    pub id: Id<C2LineItem>,
    pub invoice_id: Option<Id<C2Invoice>>,
    pub amount: Option<i32>,
}
crate::ser_model!(C2LineItem);

// ---- clubs, members, memberships: a through link with a scope -----------------------------------

/// `Club`: `has_many :favorites, -> { where(memberships: { favorite: true }) }, through:
/// :memberships` is a through over `favorite_memberships`, the link that carries the condition.
#[model(table_name = "clubs")]
#[has_many(memberships: CMembership, foreign_key = club_id)]
#[has_many(
    favorite_memberships: CMembership,
    foreign_key = club_id,
    scope = |q| q.filter(CMembership::favorite.eq(true))
)]
#[has_many(favorites: CMember, through = favorite_memberships, source = member)]
#[has_many(
    custom_memberships: CMembership,
    foreign_key = club_id,
    scope = |q| q.filter(CMembership::favorite.eq(true))
)]
#[has_many(custom_favorites: CMember, through = custom_memberships, source = member)]
#[has_one(membership: CMembership, foreign_key = club_id)]
pub struct CClub {
    pub id: Id<CClub>,
    pub name: Option<String>,
    pub category_id: Option<i32>,
}
crate::ser_model!(CClub);

/// `Member`: `has_many :favorite_memberships, -> { where(favorite: true) }`, `has_many :clubs,
/// through: :favorite_memberships`.
#[model(table_name = "members")]
#[has_many(
    favorite_memberships: CMembership,
    foreign_key = member_id,
    scope = |q| q.filter(CMembership::favorite.eq(true))
)]
#[has_many(clubs: CClub, through = favorite_memberships, source = club)]
pub struct CMember {
    pub id: Id<CMember>,
    pub name: Option<String>,
    pub member_type_id: Option<i64>,
    pub admittable_type: Option<String>,
    pub admittable_id: Option<i64>,
}
crate::ser_model!(CMember);

/// `Membership`: `belongs_to :club`, `belongs_to :member`.
#[model(table_name = "memberships")]
#[belongs_to(club: CClub)]
#[belongs_to(member: CMember)]
pub struct CMembership {
    pub id: Id<CMembership>,
    pub joined_on: Option<NaiveDateTime>,
    pub club_id: Option<Id<CClub>>,
    pub member_id: Option<Id<CMember>>,
    #[column(default)]
    pub favorite: Option<bool>,
    #[column(name = "type")]
    pub type_: Option<i32>,
    #[timestamp(none)]
    pub created_at: Option<NaiveDateTime>,
    #[timestamp(none)]
    pub updated_at: Option<NaiveDateTime>,
}
crate::ser_model!(CMembership);

// ---- topics and replies with a counter cache --------------------------------------------------

/// `Topic`: `has_many :replies, dependent: :destroy`, `has_many :approved_replies, -> { approved },
/// class_name: "Reply", counter_cache: "replies_count"`.
#[model(table_name = "topics")]
#[has_many(replies: CReply, foreign_key = parent_id, dependent = delete)]
#[has_many(
    approved_replies: CReply,
    foreign_key = parent_id,
    scope = |q| q.filter(CReply::approved.eq(true))
)]
pub struct CTopic {
    pub id: Id<CTopic>,
    pub title: Option<String>,
    #[column(default)]
    pub replies_count: Option<i32>,
}
crate::ser_model!(CTopic);

/// `Reply < Topic`: `belongs_to :topic, foreign_key: "parent_id", counter_cache: true`.
#[model(table_name = "topics")]
#[belongs_to(topic: CTopic, foreign_key = parent_id, counter_cache = replies_count)]
pub struct CReply {
    pub id: Id<CReply>,
    pub title: Option<String>,
    pub approved: Option<bool>,
    pub parent_id: Option<Id<CTopic>>,
    #[column(name = "type")]
    pub type_: Option<String>,
}
crate::ser_model!(CReply);
